//! 14 Werkzeuge, bestätigte Einzelimpulse, Flugtreffer, unabhängiges
//! Schmelzzischen. Kein doppeltes Auslösen beim Senden einer Action.
use super::{
    events::AudioSet,
    mixer::{AudioRequests, Bus},
};
use crate::{
    balancing::{Balancing, strata::ToolFamily},
    heat_tools::StrikeEvents,
    input::{CameraMode, InputMode},
    net::sync::NetStatus,
    planet::{grid::PlanetGrid, ice::IceWorld},
    projectiles::Projectiles,
    session::{
        GameState, LocalPlayer, Players, Role, RoundSetup, SimSet, SnapshotEpoch, TickHits,
        TickThaw, types::*,
    },
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pulse,
    Continuous,
    Projectile,
}
fn kind(key: &str) -> Option<Kind> {
    Some(match key {
        "atem" | "feuerstock" => Kind::Pulse,
        "feuerzeug"
        | "sturmfeuerzeug"
        | "bunsenbrenner"
        | "unkrautbrenner"
        | "doppel_unkrautbrenner"
        | "flammenwerfer"
        | "grosser_flammenwerfer"
        | "lava_gun" => Kind::Continuous,
        "lavawerfer" | "plasmapistole" | "plasmagewehr" | "plasmawerfer" => Kind::Projectile,
        _ => return None,
    })
}
fn file(key: &str) -> String {
    format!("audio/tools/{key}.wav")
}
fn impact_key(values: &Balancing, shape: HitShape, cap: Option<f64>) -> Option<String> {
    if cap.is_some() {
        return None;
    }
    let HitShape::Disc { radius_m, .. } = shape else {
        return None;
    };
    values
        .projektile
        .iter()
        .find(|(_, s)| {
            let r = (s.flaeche_m2 / std::f64::consts::PI).sqrt();
            (r - radius_m).abs() < r * 1e-5
        })
        .map(|(k, _)| k.clone())
}
fn launch_key(p: &str, held: Option<&str>) -> &'static str {
    match p {
        "lava" => "lavawerfer",
        "plasmaball" => "plasmawerfer",
        _ if held == Some("plasmagewehr") => "plasmagewehr",
        _ => "plasmapistole",
    }
}
fn surface(shape: HitShape) -> DVec3 {
    match shape {
        HitShape::Disc { center, .. } => center,
        HitShape::Lane { from, to, .. } => (from + to).normalize_or(from),
        HitShape::Cone { to, .. } => to,
    }
}
fn valid_position(pos: DVec3) -> bool {
    pos.is_finite() && pos.length_squared().is_finite() && pos.length_squared() > 0.
}
/// Real accepted ground contact, not a second hit calculation. E110 owns the
/// material-contact sounds for volume worlds; this is only spatial position.
fn contact_position(grid: &PlanetGrid, ice: Option<&IceWorld>, shape: HitShape) -> Option<DVec3> {
    let direction = surface(shape).try_normalize()?;
    if let Some(volume) = ice.and_then(IceWorld::volume) {
        let position = direction * volume.outer_radius(grid, direction)?;
        return valid_position(position).then_some(position);
    }
    let position = direction * grid.radius();
    valid_position(position).then_some(position)
}
fn cause_key(c: Cause) -> String {
    match c {
        Cause::Player(p) => format!("p{}", p.0),
        Cause::Vehicle(v) => format!("v{}", v.0),
        Cause::Robot(r) => format!("r{}", r.0),
        Cause::Dev => "dev".into(),
    }
}
// All durations here are audio presentation only. The existing recorded breath
// clip is 0.52s, so do not stack it with itself even at the lowest variant.
const BREATH_REPEAT_S: f64 = 0.58;
const LEGACY_HISS_HOLD_S: f64 = 0.11;
const GUEST_VOLUME_LEASE_S: f64 = 0.75;
const RECENT_FLIGHT_IDS: usize = 128;

#[derive(Clone)]
struct Hiss {
    pos: DVec3,
    gain: f32,
    at: f64,
}
#[derive(Resource, Default)]
struct ToolAudio {
    // Fixed tick and rendered frame may observe a snapshot in either order.
    event_epoch: Option<u64>,
    events_active: bool,
    serial: u32,
    seen: BTreeMap<u32, (PlayerId, String)>,
    observed_flights: VecDeque<u32>,
    strikes: BTreeMap<PlayerId, u64>,
    hiss: BTreeMap<Cause, Hiss>,
    hiss_active: BTreeSet<Cause>,
    looping: BTreeSet<PlayerId>,
    loop_epoch: Option<u64>,
    lighter_ready: BTreeSet<PlayerId>,
    breath_observed: BTreeSet<PlayerId>,
    last_breath: BTreeMap<PlayerId, f64>,
    lease_epoch: Option<u64>,
    guest_tick: Option<u64>,
    guest_tick_seen: f64,
}
impl ToolAudio {
    fn breath_due(&mut self, id: PlayerId, now: f64) -> bool {
        if !now.is_finite()
            || self
                .last_breath
                .get(&id)
                .is_some_and(|last| now < *last || now - *last < BREATH_REPEAT_S)
        {
            return false;
        }
        self.last_breath.insert(id, now);
        true
    }
    fn variation(&mut self) -> f32 {
        self.serial = self.serial.wrapping_add(1);
        0.94 + (self.serial.wrapping_mul(2654435761) % 13) as f32 * 0.01
    }
    fn guest_volume_fresh(&mut self, role: Role, e: u64, tick: Option<u64>, now: f64) -> bool {
        if role != Role::Guest {
            return true;
        }
        if self.lease_epoch != Some(e) {
            self.lease_epoch = Some(e);
            self.guest_tick = None;
            self.guest_tick_seen = now;
        }
        let Some(tick) = tick else {
            return true;
        }; // Protocol7 legacy path
        if !now.is_finite() || self.guest_tick.is_some_and(|old| tick < old) {
            return false;
        }
        if self.guest_tick != Some(tick) {
            self.guest_tick = Some(tick);
            self.guest_tick_seen = now;
        }
        now >= self.guest_tick_seen && now - self.guest_tick_seen <= GUEST_VOLUME_LEASE_S
    }
    fn stop_hiss(&mut self, req: &mut AudioRequests) {
        self.hiss.clear();
        for c in std::mem::take(&mut self.hiss_active) {
            req.stop(format!("ice/{}", cause_key(c)));
        }
    }
    fn stop_sources(&mut self, req: &mut AudioRequests) {
        self.stop_hiss(req);
        for p in std::mem::take(&mut self.looping) {
            req.stop(format!("tool/{}", p.0));
        }
        self.loop_epoch = None;
        self.lighter_ready.clear();
        self.breath_observed.clear();
        self.last_breath.clear();
    }
    fn remember_flight(&mut self, id: u32) -> bool {
        if self.observed_flights.contains(&id) {
            return false;
        }
        if self.observed_flights.len() == RECENT_FLIGHT_IDS {
            self.observed_flights.pop_front();
        }
        self.observed_flights.push_back(id);
        true
    }
    fn baseline_events(
        &mut self,
        e: u64,
        active: bool,
        seen: BTreeMap<u32, (PlayerId, String)>,
        strikes: BTreeMap<PlayerId, u64>,
    ) {
        if self.event_epoch != Some(e) {
            self.observed_flights.clear();
            self.strikes.clear();
        }
        for (id, serial) in strikes {
            let prior = self.strikes.entry(id).or_default();
            if serial.wrapping_sub(*prior) <= u64::MAX / 2 {
                *prior = serial;
            }
        }
        for &id in seen.keys() {
            self.remember_flight(id);
        }
        self.event_epoch = Some(e);
        self.events_active = active;
        self.seen = seen;
    }
}
/// A remote missing/invalid position must never fall back to the local
/// non-spatial channel (which is louder and gets highest mixer priority).
fn source(players: &Players, owner: PlayerId, local: PlayerId) -> Option<Option<DVec3>> {
    let player = players
        .get(owner)
        .filter(|p| p.connected && valid_position(p.pose.pos))?;
    Some((owner != local).then_some(player.pose.pos))
}
fn local_play_allowed(
    owner: PlayerId,
    local: PlayerId,
    mode: Option<InputMode>,
    camera: Option<CameraMode>,
) -> bool {
    owner != local
        || (mode.is_none_or(|m| m == InputMode::Play)
            && camera.is_none_or(|c| c == CameraMode::Walk))
}
/// Only the real confirmed flight IDs and actual legacy/authority output
/// events can request these transients. Protocol7 volume coalescing cannot
/// reconstruct missed ephemeral events; do not fabricate them from Held or
/// from the E110 material contact receipt.
fn confirmed(
    time: Res<Time<Real>>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    proj: Res<Projectiles>,
    hits: Res<TickHits>,
    thaw: Res<TickThaw>,
    ice: Option<Res<IceWorld>>,
    strike_events: Option<Res<StrikeEvents>>,
    epoch: Option<Res<SnapshotEpoch>>,
    role: Option<Res<Role>>,
    mode: Option<Res<InputMode>>,
    net: Option<Res<NetStatus>>,
    mut state: ResMut<ToolAudio>,
    mut req: ResMut<AudioRequests>,
) {
    let e = epoch.as_ref().map_or(0, |e| e.0);
    let role = role.as_deref().copied().unwrap_or(Role::Solo);
    let now = time.elapsed_secs_f64();
    let volume = ice.as_deref().and_then(IceWorld::volume);
    let next: BTreeMap<_, _> = proj
        .flying
        .iter()
        .map(|p| (p.id, (p.owner, p.key.clone())))
        .collect();
    let next_strikes: BTreeMap<_, _> = strike_events
        .as_deref()
        .into_iter()
        .flat_map(|events| events.latest.iter())
        .map(|(&id, event)| (id, event.serial))
        .collect();
    let active =
        super::world::confirmed_world_active(role, mode.as_deref().copied(), net.as_deref());
    if state.event_epoch != Some(e) || !active || !state.events_active {
        // Changed epoch or connection-loss recovery: the observed snapshot is
        // a baseline, never a batch of new transients. No old impact or wheel.
        state.stop_hiss(&mut req);
        state.baseline_events(e, active, next, next_strikes);
        return;
    }
    if !state.guest_volume_fresh(role, e, volume.map(|v| v.simulation_tick), now) {
        // Do not renew a stale snapshot by clearing the lease; its next true
        // newer tick may carry a new flight ID. Preserve the cursors.
        state.stop_hiss(&mut req);
        return;
    }
    let mut launched = BTreeSet::new();
    for p in &proj.flying {
        let Some(pos) = source(&players, p.owner, local.0) else {
            continue;
        };
        if !matches!(p.key.as_str(), "lava" | "plasma" | "plasmaball") {
            continue;
        }
        if state.remember_flight(p.id)
            && !state.seen.contains_key(&p.id)
            && launched.insert(p.owner)
        {
            // Currently selected tool is not an authoritative historical
            // subtype after a guest-coalesced packet. Use its family sound.
            let held = (role != Role::Guest)
                .then(|| players.get(p.owner).map(|p| p.tool.as_str()))
                .flatten();
            // Same generic plasma sample if its precise prior tool is not known
            // on a coalesced snapshot. Never infer a different physical event.
            let variation = state.variation();
            req.one_shot(
                file(launch_key(&p.key, held)),
                Bus::Tools,
                pos,
                0.73,
                variation,
            );
        }
    }
    // Existing genuine serial from record_strikes, not a second hit classifier.
    for (&owner, &serial) in &next_strikes {
        if let Some(previous) = state.strikes.get(&owner) {
            // The serial is local to this epoch. Equal/old is not a new event.
            if serial == *previous || serial.wrapping_sub(*previous) > u64::MAX / 2 {
                continue;
            }
        } else if serial == 0 {
            continue;
        }
        if let Some(pos) = source(&players, owner, local.0) {
            let v = state.variation();
            req.critical_shot(file("feuerstock"), Bus::Tools, pos, 0.76, v);
        }
    }
    let mut impacts = BTreeSet::new();
    for hit in &hits.0 {
        let Cause::Player(owner) = hit.cause else {
            continue;
        };
        // Keep the existing game-impact presentation classification. On the
        // actual volume authority, require the already-stamped family too;
        // no impact inferred just from the later selected tool or melt receipt.
        let Some(key) = impact_key(&values, hit.shape, hit.max_area_m2) else {
            continue;
        };
        if volume.is_some()
            && !hit
                .thermal
                .is_some_and(|thermal| ToolFamily::for_projectile_key(&key) == Some(thermal.family))
        {
            continue;
        }
        let Some(pos) = contact_position(&grid, ice.as_deref(), hit.shape) else {
            continue;
        };
        if impacts.insert((owner, key.clone())) {
            // An accepted immediate impact may not leave a flying snapshot.
            // Only authority can identify this in the current simulation tick;
            // legacy/volume guests must not invent launch audio after a gap.
            let known = state.seen.values().any(|(id, k)| *id == owner && k == &key)
                || next.values().any(|(id, k)| *id == owner && k == &key);
            if role == Role::Guest && !known {
                // No exact prior flight observation: do not guess an impact
                // identity from only an older/coalesced geometric receipt.
                continue;
            }
            if role != Role::Guest && !known && launched.insert(owner) {
                if let Some(source) = source(&players, owner, local.0) {
                    let v = state.variation();
                    let held = players.get(owner).map(|p| p.tool.as_str());
                    req.one_shot(file(launch_key(&key, held)), Bus::Tools, source, 0.64, v);
                }
            }
            let v = state.variation();
            req.critical_shot(
                file(&format!("impact_{key}")),
                Bus::Tools,
                Some(pos),
                0.71,
                v,
            );
        }
    }
    for &id in next.keys() {
        state.remember_flight(id);
    }
    state.seen = next;
    // A lower serial cannot rewind our cursor. Missing player record means a
    // later fresh epoch/real source will be observed, never an old event again.
    for (id, serial) in next_strikes {
        let previous = state.strikes.entry(id).or_default();
        if serial.wrapping_sub(*previous) <= u64::MAX / 2 {
            *previous = serial;
        }
    }
    // Modern actual volume material removal has its own validated E110 receipt
    // and contact textures; no second generic hiss built from the area mirror.
    if volume.is_some() {
        state.stop_hiss(&mut req);
        return;
    }
    let mut area = BTreeMap::<Cause, f64>::new();
    for d in &thaw.0 {
        if d.direct_m2.is_finite() && d.direct_m2 > 0. && d.cause != Cause::Dev {
            *area.entry(d.cause).or_default() += d.direct_m2;
        }
    }
    for (cause, area) in area.into_iter().filter(|(_, area)| area.is_finite()) {
        // Multiple fields/parts in an actual accepted removal yield one
        // connected texture at the real contact, not arbitrary area counts.
        if let Some(pos) = hits
            .0
            .iter()
            .filter(|h| h.cause == cause)
            .find_map(|h| contact_position(&grid, ice.as_deref(), h.shape))
        {
            state.hiss.insert(
                cause,
                Hiss {
                    pos,
                    gain: (0.25 + area.sqrt() as f32 * 0.2).min(0.7),
                    at: now,
                },
            );
        }
    }
}
fn loops(
    time: Res<Time<Real>>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    epoch: Option<Res<SnapshotEpoch>>,
    role: Option<Res<Role>>,
    mode: Option<Res<InputMode>>,
    camera: Option<Res<CameraMode>>,
    net: Option<Res<NetStatus>>,
    ice: Option<Res<IceWorld>>,
    mut state: ResMut<ToolAudio>,
    mut req: ResMut<AudioRequests>,
) {
    let e = epoch.as_ref().map_or(0, |e| e.0);
    let role = role.as_deref().copied().unwrap_or(Role::Solo);
    let mode = mode.as_deref().copied();
    let camera = camera.as_deref().copied();
    let volume = ice.as_deref().and_then(IceWorld::volume);
    let now = time.elapsed_secs_f64();
    if !super::world::confirmed_world_active(role, mode, net.as_deref())
        || !state.guest_volume_fresh(role, e, volume.map(|v| v.simulation_tick), now)
    {
        state.stop_sources(&mut req);
        return;
    }
    // Old epoch voices are retired by existing Mixer epoch handling; do not
    // emit a new wheel or breath merely because a restored state is held.
    let same_snapshot = state.loop_epoch == Some(e);
    if !same_snapshot {
        state.looping.clear();
        state.lighter_ready.clear();
        state.breath_observed.clear();
        state.last_breath.clear();
        if state.event_epoch != Some(e) {
            state.stop_hiss(&mut req);
        }
    }
    let mut ready = BTreeSet::new();
    let mut live = BTreeSet::new();
    let mut observed = BTreeSet::new();
    for p in &players.0 {
        if p.vehicle.is_some() || !local_play_allowed(p.id, local.0, mode, camera) {
            continue;
        }
        let Some(pos) = source(&players, p.id, local.0) else {
            continue;
        };
        observed.insert(p.id);
        if !p.using_tool || p.tool != "feuerzeug" {
            ready.insert(p.id);
        }
        // Real confirmed exertion can sound even on clear ground/in the air;
        // never turn this local held state into a synthetic ice-contact sound.
        if p.using_tool && p.tool == "atem" {
            if !same_snapshot || !state.breath_observed.contains(&p.id) {
                state.last_breath.insert(p.id, now);
            } else if state.breath_due(p.id, now) {
                let v = state.variation();
                req.one_shot(file("atem"), Bus::Tools, pos, 0.57, v);
            }
        }
        if !p.using_tool || kind(&p.tool) != Some(Kind::Continuous) {
            continue;
        }
        live.insert(p.id);
        if p.tool == "feuerzeug" && same_snapshot && state.lighter_ready.contains(&p.id) {
            req.one_shot(file("feuerzeug_ignite"), Bus::Tools, pos, 0.65, 1.);
        }
        // Same player key: existing Mixer replaces the old path with a
        // fade on tool switch, and keeps the existing sink on steady holding.
        req.looping(
            format!("tool/{}", p.id.0),
            file(&p.tool),
            Bus::Tools,
            pos,
            0.65,
            1.,
        );
    }
    for p in state.looping.difference(&live) {
        req.stop(format!("tool/{}", p.0));
    }
    state.looping = live;
    state.lighter_ready = ready;
    state.last_breath.retain(|p, _| observed.contains(p));
    state.breath_observed = observed;
    state.loop_epoch = Some(e);
    if volume.is_some() {
        state.stop_hiss(&mut req);
        return;
    }
    state
        .hiss
        .retain(|_, h| now >= h.at && now - h.at <= LEGACY_HISS_HOLD_S);
    let mut new = BTreeSet::new();
    for (&cause, h) in &state.hiss {
        new.insert(cause);
        req.confirmed_loop(
            format!("ice/{}", cause_key(cause)),
            file("ice_hiss"),
            Bus::Tools,
            Some(h.pos),
            h.gain,
            1.,
        );
    }
    for c in state.hiss_active.difference(&new) {
        req.stop(format!("ice/{}", cause_key(*c)));
    }
    state.hiss_active = new;
}
pub struct ToolAudioPlugin;
impl Plugin for ToolAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ToolAudio>()
            .add_systems(
                RoundSetup,
                |mut s: ResMut<ToolAudio>, epoch: Option<Res<SnapshotEpoch>>| {
                    *s = default();
                    s.event_epoch = Some(epoch.as_ref().map_or(0, |e| e.0));
                    s.events_active = true;
                },
            )
            .add_systems(
                FixedUpdate,
                confirmed
                    .after(crate::heat_tools::record_strikes)
                    .in_set(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                loops
                    .in_set(AudioSet::Collect)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lighter_wheel_once_per_press_and_never_on_snapshot() {
        let mut players = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            players.join(
                id,
                PlayerPose {
                    pos: DVec3::Y,
                    look: DVec3::Z,
                },
            );
            players.get_mut(id).unwrap().tool = "feuerzeug".into();
        }
        let mut app = App::new();
        app.insert_resource(players)
            .init_resource::<Time<Real>>()
            .init_resource::<LocalPlayer>()
            .init_resource::<SnapshotEpoch>()
            .init_resource::<ToolAudio>()
            .add_systems(Update, loops);
        let tick = |app: &mut App, host, guest| {
            let mut players = app.world_mut().resource_mut::<Players>();
            players.get_mut(PlayerId::HOST).unwrap().using_tool = host;
            players.get_mut(PlayerId::GUEST).unwrap().using_tool = guest;
            app.insert_resource(AudioRequests::default());
            app.world_mut().run_schedule(Update);
            app.world().resource::<AudioRequests>().queued()
        };
        assert_eq!(tick(&mut app, false, false), 0);
        assert_eq!(tick(&mut app, true, false), 2); // wheel + flame
        assert_eq!(tick(&mut app, true, false), 1);
        assert_eq!(tick(&mut app, true, true), 3); // only guest ignites
        assert_eq!(tick(&mut app, false, true), 2); // stop + guest loop
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        assert_eq!(tick(&mut app, true, true), 2); // two restored loops
        assert_eq!(tick(&mut app, false, false), 2);
        assert_eq!(tick(&mut app, true, true), 4);
        for (tool, count) in [("sturmfeuerzeug", 2), ("feuerzeug", 3)] {
            app.world_mut()
                .resource_mut::<Players>()
                .get_mut(PlayerId::HOST)
                .unwrap()
                .tool = tool.into();
            assert_eq!(tick(&mut app, true, true), count);
        }
    }

    #[test]
    fn alle_vierzehn_werkzeugtypen_haben_klang() {
        let values = Balancing::load();
        assert_eq!(values.werkzeuge.len(), 14);
        for k in values.werkzeuge.keys() {
            assert!(kind(k).is_some(), "{k}");
            assert!(
                std::path::Path::new("assets").join(file(k)).is_file(),
                "{k}"
            )
        }
    }
}

#[cfg(test)]
mod e50_perception_tests {
    use super::*;
    use crate::{heat_tools::StrikeEvent, planet::grid::PlanetGrid};
    use std::time::Duration;

    fn people() -> Players {
        let mut p = Players::default();
        for (id, pos) in [
            (PlayerId::HOST, DVec3::Y * 12.),
            (PlayerId::GUEST, DVec3::new(1., 12., 0.)),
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
    fn frame_app(role: Role) -> App {
        let mut app = App::new();
        app.insert_resource(role)
            .insert_resource(NetStatus::Connected)
            .insert_resource(people())
            .init_resource::<LocalPlayer>()
            .init_resource::<InputMode>()
            .init_resource::<CameraMode>()
            .init_resource::<SnapshotEpoch>()
            .init_resource::<Time<Real>>()
            .init_resource::<ToolAudio>()
            .init_resource::<AudioRequests>()
            .add_systems(Update, loops);
        app
    }
    fn output_app(role: Role) -> App {
        let mut app = frame_app(role);
        app.insert_resource(Balancing::load())
            .insert_resource(PlanetGrid::new(12., 100.))
            .init_resource::<Projectiles>()
            .init_resource::<TickHits>()
            .init_resource::<TickThaw>()
            .init_resource::<StrikeEvents>()
            .add_systems(FixedUpdate, confirmed);
        app
    }
    fn advance(app: &mut App, seconds: f64) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs_f64(seconds));
    }
    fn frame(app: &mut App) -> usize {
        app.insert_resource(AudioRequests::default());
        app.world_mut().run_schedule(Update);
        app.world().resource::<AudioRequests>().queued()
    }
    fn output(app: &mut App) -> usize {
        app.insert_resource(AudioRequests::default());
        app.world_mut().run_schedule(FixedUpdate);
        app.world().resource::<AudioRequests>().queued()
    }
    fn held(app: &mut App, id: PlayerId, tool: &str, using: bool) {
        let mut players = app.world_mut().resource_mut::<Players>();
        let p = players.get_mut(id).unwrap();
        p.tool = tool.into();
        p.using_tool = using;
    }
    #[test]
    fn e50_confirmed_breath_on_clear_ground_does_not_stack_with_repeat_press() {
        let mut app = frame_app(Role::Host);
        assert_eq!(frame(&mut app), 0);
        held(&mut app, PlayerId::HOST, "atem", true);
        assert_eq!(
            frame(&mut app),
            1,
            "held exertion, no hit or melt receipt needed"
        );
        advance(&mut app, 0.1);
        assert_eq!(frame(&mut app), 0);
        held(&mut app, PlayerId::HOST, "atem", false);
        assert_eq!(frame(&mut app), 0);
        held(&mut app, PlayerId::HOST, "atem", true);
        assert_eq!(
            frame(&mut app),
            0,
            "rapid press must not stack the same breath sample"
        );
        advance(&mut app, 0.49);
        assert_eq!(frame(&mut app), 1);
        held(&mut app, PlayerId::HOST, "atem", false);
        advance(&mut app, 0.7);
        assert_eq!(frame(&mut app), 0);
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        held(&mut app, PlayerId::HOST, "atem", true);
        assert_eq!(frame(&mut app), 0, "restored state is not a new pulse");
        advance(&mut app, 0.59);
        assert_eq!(frame(&mut app), 1);
    }
    #[test]
    fn e50_real_held_loop_stops_on_local_menu_seat_loss_and_resume_without_wheel() {
        let mut app = frame_app(Role::Guest);
        app.insert_resource(LocalPlayer(PlayerId::GUEST));
        assert_eq!(frame(&mut app), 0);
        held(&mut app, PlayerId::HOST, "feuerzeug", true);
        held(&mut app, PlayerId::GUEST, "feuerzeug", true);
        assert_eq!(frame(&mut app), 4, "two independent accepted transitions");
        assert_eq!(
            frame(&mut app),
            2,
            "one loop key per participant, no repeat ignition"
        );
        app.insert_resource(InputMode::Menu);
        assert_eq!(
            frame(&mut app),
            2,
            "one remote loop and an explicit own stop"
        );
        assert_eq!(
            app.world().resource::<ToolAudio>().looping,
            BTreeSet::from([PlayerId::HOST])
        );
        app.insert_resource(NetStatus::Lost("test".into()));
        assert_eq!(frame(&mut app), 1, "retained remote snapshot must stop");
        assert_eq!(frame(&mut app), 0);
        app.insert_resource(NetStatus::Connected)
            .insert_resource(InputMode::Play);
        assert_eq!(
            frame(&mut app),
            2,
            "resume real held loops without phantom ignition"
        );
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .vehicle = Some(VehicleId(4));
        assert_eq!(frame(&mut app), 2, "seated participant stops own tool loop");
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .connected = false;
        assert_eq!(frame(&mut app), 1);
        assert_eq!(frame(&mut app), 0);
    }
    fn set_strike(app: &mut App, serial: u64) {
        app.world_mut()
            .resource_mut::<StrikeEvents>()
            .latest
            .insert(
                PlayerId::HOST,
                StrikeEvent {
                    serial,
                    target: DVec3::Y,
                },
            );
    }
    #[test]
    fn e50_actual_confirmed_serial_no_duplicate_rollback_or_snapshot_replay() {
        let mut app = output_app(Role::Guest);
        set_strike(&mut app, 13);
        assert_eq!(output(&mut app), 0, "snapshot baseline");
        set_strike(&mut app, 14);
        assert_eq!(output(&mut app), 1);
        assert_eq!(output(&mut app), 0, "same serial repeated");
        set_strike(&mut app, 13);
        assert_eq!(output(&mut app), 0, "rollback silent");
        set_strike(&mut app, 14);
        assert_eq!(output(&mut app), 0, "rollback cannot rewind cursor");
        app.insert_resource(NetStatus::Lost("test".into()));
        set_strike(&mut app, 15);
        assert_eq!(output(&mut app), 0);
        app.insert_resource(NetStatus::Connected);
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        assert_eq!(output(&mut app), 0);
        set_strike(&mut app, 16);
        assert_eq!(output(&mut app), 1);
        assert_eq!(output(&mut app), 0);
    }
    #[test]
    fn e50_observed_transient_ids_cannot_be_replayed_and_are_bounded() {
        // Presentation cursor only; this list has no effect on simulation.
        let mut a = ToolAudio::default();
        for id in 0..RECENT_FLIGHT_IDS as u32 {
            assert!(a.remember_flight(id));
        }
        assert!(!a.remember_flight(10));
        assert!(a.remember_flight(128));
        assert_eq!(a.observed_flights.len(), RECENT_FLIGHT_IDS);
        a.baseline_events(
            2,
            true,
            BTreeMap::from([(8, (PlayerId::HOST, "legacy".into()))]),
            BTreeMap::new(),
        );
        assert!(!a.remember_flight(8));
        assert_eq!(a.observed_flights.len(), 1);
    }
    #[test]
    fn e50_guest_lease_stops_stale_and_rejects_rollback_without_self_renewal() {
        let mut a = ToolAudio::default();
        assert!(a.guest_volume_fresh(Role::Guest, 2, Some(12), 0.));
        assert!(a.guest_volume_fresh(Role::Guest, 2, Some(12), 0.5));
        assert!(!a.guest_volume_fresh(Role::Guest, 2, Some(12), 0.8));
        assert!(!a.guest_volume_fresh(Role::Guest, 2, Some(12), 0.9));
        assert!(!a.guest_volume_fresh(Role::Guest, 2, Some(11), 1.));
        assert!(a.guest_volume_fresh(Role::Guest, 2, Some(13), 1.));
        assert!(a.guest_volume_fresh(Role::Guest, 3, Some(11), 1.1));
        assert!(
            a.guest_volume_fresh(Role::Guest, 3, None, 4.),
            "unchanged legacy receipt route"
        );
    }
    fn actual_area_metadata(cause: Cause, direct: f64, hex: u32) -> ThawDelta {
        ThawDelta {
            hex: HexId(hex),
            cause,
            direct_m2: direct,
            auto_m2: 1.,
            completed: false,
            hex_thawed_m2: 2.,
        }
    }
    #[test]
    fn e50_legacy_direct_removal_one_hiss_for_multiple_parts_not_automatic_area() {
        let mut app = output_app(Role::Solo);
        assert_eq!(output(&mut app), 0);
        assert_eq!(frame(&mut app), 0);
        let cause = Cause::Robot(RobotId(9));
        app.world_mut().resource_mut::<TickHits>().0 = vec![SurfaceHit {
            cause,
            shape: HitShape::Disc {
                center: DVec3::Y,
                radius_m: 1.,
            },
            max_area_m2: None,
            thermal: None,
        }];
        app.world_mut().resource_mut::<TickThaw>().0 = vec![
            actual_area_metadata(cause, 1., 0),
            actual_area_metadata(cause, 2., 1),
            actual_area_metadata(Cause::Robot(RobotId(10)), 0., 2),
        ];
        assert_eq!(
            output(&mut app),
            0,
            "no standalone tool impact invented for machine metadata"
        );
        let s = app.world().resource::<ToolAudio>();
        assert_eq!(s.hiss.len(), 1);
        assert_eq!(s.hiss[&cause].pos, DVec3::Y * 12.);
        assert_eq!(frame(&mut app), 1);
        app.world_mut().resource_mut::<TickThaw>().0 = vec![actual_area_metadata(cause, 0., 0)];
        advance(&mut app, 0.2);
        assert_eq!(output(&mut app), 0);
        assert_eq!(
            frame(&mut app),
            1,
            "one explicit stop, automatic area did not renew hiss"
        );
        assert_eq!(frame(&mut app), 0);
    }
    #[test]
    fn e50_remote_invalid_position_never_becomes_nonspatial_own_source() {
        let mut p = people();
        assert_eq!(source(&p, PlayerId::HOST, PlayerId::HOST), Some(None));
        assert_eq!(
            source(&p, PlayerId::GUEST, PlayerId::HOST),
            Some(Some(DVec3::new(1., 12., 0.)))
        );
        p.get_mut(PlayerId::GUEST).unwrap().pose.pos = DVec3::splat(f64::NAN);
        assert_eq!(source(&p, PlayerId::GUEST, PlayerId::HOST), None);
        assert_eq!(source(&p, PlayerId(5), PlayerId::HOST), None);
    }
}

#[cfg(test)]
mod e87_breath_tests {
    use super::*;
    #[test]
    fn e87_atem_30_tick_treffer_aber_hoechstens_drei_klangimpulse() {
        let mut audio = ToolAudio::default();
        let mut n = 0;
        for i in 0..30 {
            if audio.breath_due(PlayerId(0), i as f64 / 30.) {
                n += 1;
            }
        }
        assert!((2..=3).contains(&n));
        // Second player is separate. Snapshot reset clears old times.
        assert!(audio.breath_due(PlayerId(1), 0.1));
        audio.last_breath.clear();
        assert!(audio.breath_due(PlayerId(0), 0.01));
    }
}
