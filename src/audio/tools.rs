//! 14 Werkzeuge, bestätigte Einzelimpulse, Flugtreffer, unabhängiges
//! Schmelzzischen. Kein doppeltes Auslösen beim Senden einer Action.
use super::{
    events::AudioSet,
    mixer::{AudioRequests, Bus},
};
use crate::{
    balancing::Balancing,
    planet::grid::PlanetGrid,
    projectiles::Projectiles,
    session::{
        GameState, LocalPlayer, Players, RoundSetup, SimSet, SnapshotEpoch, TickHits, TickThaw,
        types::*,
    },
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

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
fn cause_key(c: Cause) -> String {
    match c {
        Cause::Player(p) => format!("p{}", p.0),
        Cause::Vehicle(v) => format!("v{}", v.0),
        Cause::Robot(r) => format!("r{}", r.0),
        Cause::Natural(id) => format!("nature_{}_{}",id.region.0,id.slot),
        Cause::Dev => "dev".into(),
    }
}
#[derive(Clone)]
struct Hiss {
    pos: DVec3,
    gain: f32,
    at: f64,
}
#[derive(Resource, Default)]
struct ToolAudio {
    epoch: Option<u64>,
    serial: u32,
    last_breath: BTreeMap<PlayerId, f64>,
    seen: BTreeMap<u32, (PlayerId, String)>,
    hiss: BTreeMap<Cause, Hiss>,
    hiss_active: BTreeSet<Cause>,
    looping: BTreeSet<PlayerId>,
    // Update may precede the next fixed tick after applying a snapshot.
    lighter_epoch: Option<u64>,
    lighter_ready: BTreeSet<PlayerId>,
}
impl ToolAudio {
    fn breath_due(&mut self, id: PlayerId, now: f64) -> bool {
        if self
            .last_breath
            .get(&id)
            .is_some_and(|last| now >= *last && now - *last < 0.48)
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
}
fn confirmed(
    time: Res<Time<Real>>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    proj: Res<Projectiles>,
    hits: Res<TickHits>,
    thaw: Res<TickThaw>,
    epoch: Option<Res<SnapshotEpoch>>,
    mut state: ResMut<ToolAudio>,
    mut req: ResMut<AudioRequests>,
) {
    let e = epoch.as_ref().map_or(0, |e| e.0);
    let next: BTreeMap<_, _> = proj
        .flying
        .iter()
        .map(|p| (p.id, (p.owner, p.key.clone())))
        .collect();
    if state.epoch != Some(e) {
        // Beim Wiedereinstieg sind laufende Geschosse und Eis alte Zustände,
        // nicht neue akustische Ereignisse.
        state.epoch = Some(e);
        state.seen = next;
        state.hiss.clear();
        state.last_breath.clear();
        return;
    }
    let source = |p: PlayerId| {
        if p == local.0 {
            None
        } else {
            players.get(p).map(|p| p.pose.pos)
        }
    };
    let mut launched = BTreeSet::new();
    for p in &proj.flying {
        if !state.seen.contains_key(&p.id) && launched.insert(p.owner) {
            let held = players.get(p.owner).map(|p| p.tool.as_str());
            let variation = state.variation();
            req.one_shot(
                file(launch_key(&p.key, held)),
                Bus::Tools,
                source(p.owner),
                0.73,
                variation,
            );
        }
    }
    let mut impulses = BTreeSet::new();
    let mut impacts = BTreeSet::new();
    for hit in &hits.0 {
        let Cause::Player(owner) = hit.cause else {
            continue;
        };
        if let Some(key) = impact_key(&values, hit.shape, hit.max_area_m2) {
            if impacts.insert((owner, key.clone())) {
                // Ein Schuss, der innerhalb eines Ticks einschlägt, hat u.U.
                // gar keinen replizierten Flugzustand. Dann einmal Zündung dazu.
                let known = state.seen.values().any(|(id, k)| *id == owner && k == &key)
                    || next.values().any(|(id, k)| *id == owner && k == &key);
                if !known && launched.insert(owner) {
                    let v = state.variation();
                    let held = players.get(owner).map(|p| p.tool.as_str());
                    req.one_shot(
                        file(launch_key(&key, held)),
                        Bus::Tools,
                        source(owner),
                        0.64,
                        v,
                    );
                }
                let v = state.variation();
                req.critical_shot(
                    file(&format!("impact_{key}")),
                    Bus::Tools,
                    Some(surface(hit.shape) * grid.radius()),
                    0.71,
                    v,
                );
            }
        } else if let Some(p) = players
            .get(owner)
            .filter(|p| kind(&p.tool) == Some(Kind::Pulse))
        {
            if impulses.insert(owner) {
                let v = state.variation();
                if p.tool == "atem" {
                    // A breath hit is continuous 30Hz gameplay work, not
                    // thirty separate 0.52s breath recordings per second.
                    if state.breath_due(owner, time.elapsed_secs_f64()) {
                        req.one_shot(file(&p.tool), Bus::Tools, source(owner), 0.57, v);
                    }
                } else {
                    req.critical_shot(file(&p.tool), Bus::Tools, source(owner), 0.76, v);
                }
            }
        }
    }
    state.seen = next;
    let mut area = BTreeMap::<Cause, f64>::new();
    for d in &thaw.0 {
        if d.direct_m2 > 0.0 && d.cause != Cause::Dev {
            *area.entry(d.cause).or_default() += d.direct_m2;
        }
    }
    for (cause, area) in area {
        // Mehrere Patches/Hexe desselben Frametreffers sind nur ein Sizzle.
        let pos = hits
            .0
            .iter()
            .find(|h| h.cause == cause)
            .map(|h| surface(h.shape) * grid.radius());
        if let Some(pos) = pos {
            state.hiss.insert(
                cause,
                Hiss {
                    pos,
                    gain: (0.25 + area.sqrt() as f32 * 0.2).min(0.7),
                    at: time.elapsed_secs_f64(),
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
    mut state: ResMut<ToolAudio>,
    mut req: ResMut<AudioRequests>,
) {
    // Only an observed transition starts the wheel. A restored flame or a
    // newly connected partner can resume the quiet loop without re-igniting.
    let e = epoch.as_ref().map_or(0, |e| e.0);
    let same_snapshot = state.lighter_epoch == Some(e);
    let mut ready = BTreeSet::new();
    let mut live = BTreeSet::new();
    for p in &players.0 {
        if !p.connected || p.vehicle.is_some() {
            continue;
        }
        if !p.using_tool || p.tool != "feuerzeug" {
            ready.insert(p.id);
        }
        if !p.using_tool || kind(&p.tool) != Some(Kind::Continuous) {
            continue;
        }
        live.insert(p.id);
        let pos = (p.id != local.0).then_some(p.pose.pos);
        if p.tool == "feuerzeug" && same_snapshot && state.lighter_ready.contains(&p.id) {
            // Mixer starts the shot immediately and fades in the bed from zero.
            req.one_shot(file("feuerzeug_ignite"), Bus::Tools, pos, 0.65, 1.);
        }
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
        req.stop(format!("tool/{}", p.0))
    }
    state.looping = live;
    state.lighter_ready = ready;
    state.lighter_epoch = Some(e);
    let now = time.elapsed_secs_f64();
    state.hiss.retain(|_, h| now - h.at <= 0.11);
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
        req.stop(format!("ice/{}", cause_key(*c)))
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
                    s.epoch = Some(epoch.as_ref().map_or(0, |e| e.0));
                },
            )
            .add_systems(
                FixedUpdate,
                confirmed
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
