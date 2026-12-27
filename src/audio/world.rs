//! Kontaktgeräusche aus replizierten Bewegungszählern, Maschinenarbeit und
//! tatsächliche Versorgung. Motoren/Antriebe bleiben im eigenen Modul.
use super::{
    events::{AudioEvent, AudioEvents, AudioSet},
    mixer::{AudioRequests, Bus},
    virtualization::Importance,
};
use crate::{
    automation::robots::Robots,
    fx::machines::MachineSupply,
    game::home_base::HomeBase,
    planet::grid::PlanetGrid,
    planet::ice::IceWorld,
    session::{GameState, LocalPlayer, Players, RoundSetup, SnapshotEpoch, types::*},
    vehicles::fleet::{Fleet, VehicleKind},
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Counters {
    step: u32,
    jump: u32,
    land: u32,
}
#[derive(Resource, Default)]
struct WorldAudio {
    epoch: Option<u64>,
    player: BTreeMap<PlayerId, Counters>,
    active: BTreeSet<String>,
}
fn path(key: &str) -> String {
    format!("audio/world/{key}.wav")
}
fn step(
    req: &mut AudioRequests,
    player: PlayerId,
    local: PlayerId,
    position: DVec3,
    ice: bool,
    seq: u32,
    actual_layer: Option<String>,
) {
    let pos = (player != local).then_some(position);
    req.one_shot(
        actual_layer.unwrap_or_else(|| path(if ice { "step_ice" } else { "step_ground" })),
        Bus::Ambience,
        pos,
        0.68,
        0.94 + (seq.wrapping_mul(7) % 11) as f32 * 0.012,
    );
}
fn jump(req: &mut AudioRequests, player: PlayerId, local: PlayerId, pos: DVec3) {
    req.one_shot(
        path("jump"),
        Bus::Ambience,
        (player != local).then_some(pos),
        0.55,
        1.,
    );
}
fn land(req: &mut AudioRequests, player: PlayerId, local: PlayerId, pos: DVec3, speed: f64) {
    req.one_shot(
        path("land"),
        Bus::Ambience,
        (player != local).then_some(pos),
        (0.25 + speed.abs() as f32 * 0.08).clamp(0.25, 0.95),
        1.01 - (speed.abs() as f32 * 0.013).min(0.15),
    );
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
    supply: Option<Res<MachineSupply>>,
    mut state: ResMut<WorldAudio>,
    mut events: ResMut<AudioEvents>,
    mut req: ResMut<AudioRequests>,
) {
    let e = epoch.as_ref().map_or(0, |e| e.0);
    if state.epoch != Some(e) {
        state.epoch = Some(e);
        state.player.clear();
        state.active.clear();
    }
    let mut connected = BTreeSet::new();
    for p in &players.0 {
        if !p.connected {
            continue;
        }
        connected.insert(p.id);
        let new = Counters {
            step: p.motion.step_seq,
            jump: p.motion.jump_seq,
            land: p.motion.land_seq,
        };
        if let Some(old) = state
            .player
            .insert(p.id, new)
            .filter(|_| p.vehicle.is_none())
        {
            if new.step != old.step && p.motion.grounded {
                // Volume mode: actual grounded support, exact exposed layer
                // and existing eligible platform, not the ice under a deck.
                let layer =
                    super::ice_layers::support_step(&ice, &grid, home.as_deref(), p.pose.pos);
                let iced = layer.is_none() && ice.is_ice(&grid, p.pose.pos.normalize_or(DVec3::Y));
                step(&mut req, p.id, local.0, p.pose.pos, iced, new.step, layer);
            }
            if new.jump != old.jump {
                jump(&mut req, p.id, local.0, p.pose.pos);
            }
            if new.land != old.land && p.motion.grounded {
                land(&mut req, p.id, local.0, p.pose.pos, p.motion.land_speed_m_s);
            }
        }
    }
    state.player.retain(|p, _| connected.contains(p));
    // Optionale lokale Signale, sofern ein Modul eine bewusst lokale, nicht
    // über die replizierten Zähler transportierte Rückmeldung benötigt.
    events.0.retain(|e| {
        match *e {
            AudioEvent::Step { player, pos, ice } => {
                step(&mut req, player, local.0, pos, ice, 0, None)
            }
            AudioEvent::Jump { player, pos } => jump(&mut req, player, local.0, pos),
            AudioEvent::Land { player, pos, speed } => land(&mut req, player, local.0, pos, speed),
            AudioEvent::Ui(_) => return true,
        }
        false
    });
    let own = players.get(local.0).and_then(|p| p.vehicle);
    let partner: BTreeSet<_> = players
        .0
        .iter()
        .filter(|p| p.id != local.0 && p.connected)
        .filter_map(|p| p.vehicle)
        .collect();
    let importance = |id| {
        if own == Some(id) {
            Importance::Own
        } else if partner.contains(&id) {
            Importance::Partner
        } else {
            Importance::Ordinary
        }
    };
    let mut live = BTreeSet::new();
    {
        let mut emit = |key: String,
                        file: &str,
                        bus: Bus,
                        pos: Option<DVec3>,
                        gain: f32,
                        rate: f32,
                        imp: Importance| {
            live.insert(key.clone());
            req.virtual_loop(key, path(file), bus, pos, gain, rate, imp, false, None);
        };
        // E87 MotionAudio owns speed-dependent airflow. No static loud wind.
        for r in robots.all.values().filter(|r| r.hex.is_some()) {
            emit(
                format!("robot/{}", r.id.0),
                if r.key == "grosser_roboter" {
                    "robot_large"
                } else {
                    "robot_small"
                },
                Bus::Machines,
                Some(r.pos),
                0.47,
                1.,
                Importance::Ordinary,
            );
            if r.working {
                emit(
                    format!("robot_work/{}", r.id.0),
                    "burner",
                    Bus::Tools,
                    Some(r.pos),
                    0.45,
                    0.96,
                    Importance::Ordinary,
                );
            }
        }
        for v in fleet.all.values() {
            if v.working {
                emit(
                    format!("work/{}", v.id.0),
                    if v.kind == VehicleKind::Raumschiff {
                        "plasmabeam"
                    } else {
                        "burner"
                    },
                    Bus::Tools,
                    Some(v.pos + v.forward * 2.),
                    0.69,
                    1.,
                    importance(v.id),
                );
            }
            if supply.as_ref().is_some_and(|s| s.is_transferring(v.id)) {
                emit(
                    format!("supply/{}", v.id.0),
                    if v.kind == VehicleKind::Raumschiff {
                        "charge"
                    } else {
                        "gas"
                    },
                    Bus::Ambience,
                    Some(v.pos),
                    0.58,
                    1.,
                    importance(v.id),
                );
            }
        }
    }
    for k in state.active.difference(&live) {
        req.stop(k.clone());
    }
    state.active = live;
}
pub struct WorldAudioPlugin;
impl Plugin for WorldAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldAudio>()
            .add_systems(RoundSetup, |mut s: ResMut<WorldAudio>| *s = default())
            .add_systems(
                Update,
                collect
                    .in_set(AudioSet::Collect)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
