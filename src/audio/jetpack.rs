//! E84: replicated jetpack state is the only source of ignition, loop and release.
//! No playback on snapshots, rejoin, seat transition or local control abort.
use super::{
    events::AudioSet,
    mixer::{AudioRequests, Bus},
};
use crate::{
    input::{CameraMode, InputMode},
    player::jetpack::Jetpacks,
    session::{GameState, LocalPlayer, Players, RoundSetup, SnapshotEpoch, types::PlayerId},
};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Seen {
    seq: u32,
    powered: bool,
}
#[derive(Resource, Default)]
struct JetpackAudio {
    seen: BTreeMap<PlayerId, Seen>,
    active: BTreeSet<PlayerId>,
    epoch: Option<u64>,
}
const IGNITE: &str = "audio/world/jetpack_ignite.wav";
const THRUST: &str = "audio/world/jetpack_thrust.wav";
const COOL: &str = "audio/world/jetpack_cool.wav";

fn key(p: PlayerId) -> String {
    format!("jetpack/{}", p.0)
}

fn collect(
    players: Res<Players>,
    packs: Res<Jetpacks>,
    local: Res<LocalPlayer>,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    epoch: Res<SnapshotEpoch>,
    mut audio: ResMut<JetpackAudio>,
    mut req: ResMut<AudioRequests>,
) {
    if audio.epoch != Some(epoch.0) {
        for p in &audio.active {
            req.stop(key(*p));
        }
        audio.active.clear();
        audio.seen.clear();
        audio.epoch = Some(epoch.0);
    }
    let mut seen = BTreeMap::new();
    let mut active = BTreeSet::new();
    for p in players
        .0
        .iter()
        .filter(|p| p.connected && p.vehicle.is_none())
    {
        if p.id == local.0 && (*mode != InputMode::Play || *camera != CameraMode::Walk) {
            // Local input lease is already relinquished, never wait on a stale
            // replicated held state while paused or in a menu.
            continue;
        }
        let Some(pack) = packs.state(p.id) else {
            continue;
        };
        let powered = pack.thrust > 0.0 && !p.motion.grounded;
        let new = Seen {
            seq: pack.ignition_seq,
            powered,
        };
        let previous = audio.seen.get(&p.id);
        let pos = (p.id != local.0).then_some(p.pose.pos + p.pose.pos.normalize_or_zero() * 1.08);
        if powered {
            active.insert(p.id);
            if previous.is_some_and(|old| old.seq != new.seq) {
                req.one_shot(IGNITE, Bus::Tools, pos, 0.82, 1.0);
            }
            req.looping(
                key(p.id),
                THRUST,
                Bus::Tools,
                pos,
                (0.25 + 0.60 * pack.thrust).clamp(0.0, 1.0),
                0.84 + 0.16 * pack.thrust,
            );
        } else if previous.is_some_and(|old| old.powered) {
            req.one_shot(COOL, Bus::Tools, pos, 0.55, 0.97);
        }
        seen.insert(p.id, new);
    }
    for p in audio.active.difference(&active) {
        req.stop(key(*p));
    }
    audio.active = active;
    audio.seen = seen;
}
pub struct JetpackAudioPlugin;
impl Plugin for JetpackAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<JetpackAudio>()
            .add_systems(RoundSetup, |mut s: ResMut<JetpackAudio>| *s = default())
            .add_systems(OnExit(GameState::Playing), |mut s: ResMut<JetpackAudio>| {
                *s = default()
            })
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
    use crate::{player::jetpack::JetpackState, session::types::*};
    use bevy::math::DVec3;
    fn tick(app: &mut App) -> usize {
        app.world_mut().insert_resource(AudioRequests::default());
        app.world_mut().run_schedule(Update);
        app.world().resource::<AudioRequests>().queued()
    }
    #[test]
    fn ignition_once_release_once_snapshot_and_seat_no_tail() {
        let mut players = Players::default();
        for p in [PlayerId::HOST, PlayerId::GUEST] {
            players.join(
                p,
                PlayerPose {
                    pos: DVec3::Y * 100.0,
                    look: DVec3::Z,
                },
            );
            players.get_mut(p).unwrap().motion.grounded = false;
        }
        let packs = Jetpacks {
            unlocked: true,
            players: [
                (PlayerId::HOST, JetpackState::default()),
                (PlayerId::GUEST, JetpackState::default()),
            ]
            .into_iter()
            .collect(),
        };
        let mut app = App::new();
        app.insert_resource(players)
            .insert_resource(packs)
            .init_resource::<LocalPlayer>()
            .init_resource::<InputMode>()
            .init_resource::<CameraMode>()
            .init_resource::<SnapshotEpoch>()
            .init_resource::<JetpackAudio>()
            .init_resource::<AudioRequests>()
            .add_systems(Update, collect);
        assert_eq!(tick(&mut app), 0);
        {
            let mut j = app.world_mut().resource_mut::<Jetpacks>();
            let j = j.players.get_mut(&PlayerId::HOST).unwrap();
            j.thrust = 0.8;
            j.ignition_seq = 1;
        }
        assert_eq!(tick(&mut app), 2); // one ignition, one loop
        assert_eq!(tick(&mut app), 1); // only loop refresh
        app.world_mut()
            .resource_mut::<Jetpacks>()
            .players
            .get_mut(&PlayerId::HOST)
            .unwrap()
            .thrust = 0.0;
        assert_eq!(tick(&mut app), 2); // cool + explicit stop
        assert_eq!(tick(&mut app), 0);
        {
            let mut j = app.world_mut().resource_mut::<Jetpacks>();
            let j = j.players.get_mut(&PlayerId::GUEST).unwrap();
            j.thrust = 1.0;
            j.ignition_seq = 4;
        }
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        assert_eq!(tick(&mut app), 1); // restored loop, no old ignition
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .vehicle = Some(VehicleId(42));
        assert_eq!(tick(&mut app), 1); // stop only on arbitrary seat, even stale thrust
        assert_eq!(tick(&mut app), 0);
        for clip in [IGNITE, THRUST, COOL] {
            let bytes = std::fs::read(std::path::Path::new("assets").join(clip)).unwrap();
            assert!(super::super::pcm::PcmClip::from_wav(&bytes).is_ok());
        }
    }
}
