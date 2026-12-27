//! E87: Rollgeraeusch an den wirklichen Reifen, Fahrtwind nach wirklichem Tempo.
//! Lokale Reservewarnung ausschliesslich bei bestaetigtem Zustandswechsel.
use super::{
    events::AudioSet,
    mixer::{AudioRequests, Bus},
};
use crate::{
    balancing::Balancing,
    fx::speed::{SpeedSample, ice_fraction},
    input::{CameraMode, InputMode},
    net::sync::NetStatus,
    planet::{grid::PlanetGrid, ice::IceWorld},
    player::jetpack::Jetpacks,
    session::{GameState, LocalPlayer, Players, Role, RoundSetup, SnapshotEpoch, types::VehicleId},
    vehicles::fleet::{Fleet, VehicleKind},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::prelude::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WarningSource {
    Vehicle(VehicleId),
    Jetpack,
}
#[derive(Default)]
struct WarningState(Option<(WarningSource, u8)>);
impl WarningState {
    fn transition(&mut self, next: Option<(WarningSource, u8)>) -> Option<u8> {
        let old = self.0;
        self.0 = next;
        match (old, next) {
            (Some((a, old)), Some((b, new))) if a == b && new > old => Some(new),
            // Same snapshot restored, entering an existing low tank or first
            // sight is not a new low-reserve event.
            _ => None,
        }
    }
}

#[derive(Resource, Default)]
struct MotionAudio {
    active: BTreeSet<String>,
    epoch: Option<u64>,
    warning: WarningState,
    last_probe: Option<f64>,
}

fn wind_gain(speed: f64, enclosed: bool) -> f32 {
    if !speed.is_finite() || speed < 0.7 {
        return 0.;
    }
    let normalized = ((speed - 0.7) / 26.).clamp(0., 1.) as f32;
    0.48 * normalized.sqrt() * if enclosed { 0.52 } else { 1. }
}
fn tyre_gain(speed: f64) -> f32 {
    if !speed.is_finite() || speed < 0.10 {
        return 0.;
    }
    0.56 * ((speed - 0.10) / 18.).clamp(0., 1.).sqrt() as f32
}
fn reserve_stage(energy: f64, capacity: f64) -> u8 {
    if capacity <= 0. {
        0
    } else if energy <= 0. {
        2
    } else if energy / capacity < 0.2 {
        1
    } else {
        0
    }
}
fn collect(
    time: Res<Time<Real>>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    bal: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    packs: Option<Res<Jetpacks>>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
    epoch: Option<Res<SnapshotEpoch>>,
    lifecycle:(Res<InputMode>,Option<Res<Role>>,Option<Res<NetStatus>>),
    camera_mode: Res<CameraMode>,
    mut state: ResMut<MotionAudio>,
    (research,powertrain):(Option<Res<crate::economy::research::ResearchState>>,Option<Res<crate::vehicles::powertrain_parts::PowertrainState>>),
    mut req: ResMut<AudioRequests>,
) {
    let now = epoch.as_ref().map_or(0, |e| e.0);
    if state.epoch != Some(now) {
        for k in &state.active {
            req.stop(k.clone());
        }
        state.active.clear();
        state.warning = WarningState::default();
        state.epoch = Some(now);
    }
    let(mode,role,net)=lifecycle;
    if !super::world::confirmed_world_active(role.as_deref().copied().unwrap_or(Role::Solo),Some(*mode),net.as_deref()){
        for key in std::mem::take(&mut state.active){req.stop(key);}
        state.warning=WarningState::default();return;
    }
    let player = players.get(local.0).filter(|p| p.connected);
    let own = player.and_then(|p| p.vehicle);
    let mut live = BTreeSet::new();
    let mut emit = |key: String, path: &'static str, pos, gain: f32, rate: f32| {
        if gain > 0.005 {
            live.insert(key.clone());
            req.looping(key, path, Bus::Ambience, pos, gain, rate);
        }
    };
    if *mode == InputMode::Play && *camera_mode != CameraMode::Fly {
        if let Some(p) = player {
            let sample = SpeedSample::from_player(p, &fleet, &bal);
            let enclosed = sample.vehicle.is_some_and(|k| k != VehicleKind::Hovercraft);
            let gain = wind_gain(sample.speed, enclosed);
            emit(
                "motion/wind".into(),
                "audio/world/motion_wind.wav",
                None,
                gain,
                0.78 + 0.65 * (sample.speed as f32 / 30.).clamp(0., 1.),
            );
        }
    }
    // Own vehicle plus at most two near actual tyres; no 48-car
    // environmental noise wall. All contacts derive from the same world.
    let eye = camera
        .single()
        .map(|t| origin.absolute(t.translation))
        .unwrap_or(origin.0);
    let mut vehicles = fleet
        .all
        .values()
        .filter(|v| {
            matches!(v.kind, VehicleKind::GKlasse | VehicleKind::Unimog)
                && v.speed.abs() > 0.10
                && (own == Some(v.id) || v.pos.distance(eye) < 42.)
        })
        .collect::<Vec<_>>();
    vehicles.sort_by(|a, b| {
        (own == Some(b.id)).cmp(&(own == Some(a.id))).then(
            a.pos
                .distance_squared(eye)
                .total_cmp(&b.pos.distance_squared(eye)),
        )
    });
    for v in vehicles.into_iter().take(3) {
        let ratio = ice_fraction(v, &grid, &ice).unwrap_or(0.);
        let inside = own == Some(v.id);
        let gain = tyre_gain(v.speed.abs()) * if inside { 0.75 } else { 0.44 };
        let rate = 0.58 + 0.91 * (v.speed.abs() as f32 / 22.).clamp(0., 1.);
        let pos = (!inside).then_some(v.pos);
        emit(
            format!("motion/tire/{}/ice", v.id.0),
            "audio/world/motion_tire_ice.wav",
            pos,
            gain * ratio,
            rate,
        );
        emit(
            format!("motion/tire/{}/rock", v.id.0),
            "audio/world/motion_tire_rock.wav",
            pos,
            gain * (1. - ratio),
            rate,
        );
    }
    for k in state.active.difference(&live) {
        req.stop(k.clone());
    }
    state.active = live;
    if std::env::var("LUNEX_AUDIO_PROBE").as_deref() == Ok("1") {
        let t = time.elapsed_secs_f64();
        if state.last_probe.is_none_or(|last| t - last >= 0.5) {
            state.last_probe = Some(t);
            if let Some(p) = player {
                let m = SpeedSample::from_player(p, &fleet, &bal);
                let enclosed = m.vehicle.is_some_and(|k| k != VehicleKind::Hovercraft);
                let wind = if *mode == InputMode::Play && *camera_mode != CameraMode::Fly {
                    wind_gain(m.speed, enclosed)
                } else {
                    0.
                };
                let icy = own
                    .and_then(|id| fleet.all.get(&id))
                    .and_then(|v| ice_fraction(v, &grid, &ice));
                info!(
                    "motion-audio t={t:.3} speed={:.2} wind={wind:.3} tyre_ice={icy:?} loops={}",
                    m.speed,
                    state.active.len()
                );
            }
        }
    }
    let warning = if let Some(v) = own.and_then(|id| fleet.all.get(&id)) {
        Some((
            WarningSource::Vehicle(v.id),
            reserve_stage(v.energy, v.capacity_upgraded(&bal,research.as_deref(),powertrain.as_deref()).unwrap_or(0.)),
        ))
    } else if let Some(p) = player
        && let Some(pack) = packs.as_ref().and_then(|j| j.state(p.id))
    {
        Some((
            WarningSource::Jetpack,
            if !p.motion.grounded && pack.reserve_s <= 0.01 {
                2
            } else {
                0
            },
        ))
    } else {
        None
    };
    if let Some(stage) = state.warning.transition(warning) {
        let path = if stage == 2 {
            "audio/world/motion_empty.wav"
        } else {
            "audio/world/motion_reserve.wav"
        };
        // UI bus is separate from movement, tools and motors. The short
        // locally confirmed alert has priority over ordinary focus clicks.
        req.critical_shot(path, Bus::Ui, None, 0.93, 1.);
    }
}
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct MotionAudioCollect;
pub struct MotionAudioPlugin;
impl Plugin for MotionAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MotionAudio>()
            .add_systems(RoundSetup, |mut s: ResMut<MotionAudio>| *s = default())
            .add_systems(
                Update,
                collect
                    .in_set(MotionAudioCollect)
                    .in_set(AudioSet::Collect)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e51_existing_tyre_collector_stops_on_guest_loss_without_altering_fleet(){
        use crate::{session::types::{PlayerId,PlayerPose,DriveIntent},vehicles::fleet::{Driver,Vehicle}};
        use bevy::{ecs::system::RunSystemOnce,math::DVec3};
        let mut world=World::new();let id=VehicleId(3);let pos=DVec3::Y*1000.;
        let mut players=Players::default();players.join(PlayerId::HOST,PlayerPose{pos,look:DVec3::X});players.get_mut(PlayerId::HOST).unwrap().vehicle=Some(id);
        players.join(PlayerId::GUEST,PlayerPose{pos:pos+DVec3::X*4.,look:DVec3::X});
        let mut fleet=Fleet::default();fleet.all.insert(id,Vehicle{id,kind:VehicleKind::GKlasse,pos,last_pos:pos,forward:DVec3::X,speed:5.,breite_stufe:0,tempo_stufe:0,driver:Some(Driver::Player(PlayerId::HOST)),intent:DriveIntent::default(),energy:20.,working:false,flying:false});
        let grid=PlanetGrid::new(1000.,20000.);world.insert_resource(IceWorld::new(&grid,98.));world.insert_resource(grid);
        world.insert_resource(players);world.insert_resource(fleet);world.insert_resource(LocalPlayer(PlayerId::GUEST));world.insert_resource(WorldOrigin(pos));
        world.insert_resource(Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap());
        world.init_resource::<Time<Real>>();world.init_resource::<MotionAudio>();world.init_resource::<AudioRequests>();world.init_resource::<SnapshotEpoch>();
        world.insert_resource(Role::Guest);world.insert_resource(InputMode::Play);world.insert_resource(CameraMode::Walk);world.insert_resource(NetStatus::Connected);
        world.run_system_once(collect).unwrap();let n=world.resource::<MotionAudio>().active.len();assert!(n>0);
        let before=world.resource::<AudioRequests>().queued();
        world.insert_resource(NetStatus::Lost("fixture".into()));world.insert_resource(InputMode::Menu);
        for p in &mut world.resource_mut::<Players>().0{p.connected=false;}
        world.run_system_once(collect).unwrap();assert_eq!(world.resource::<AudioRequests>().queued(),before+n);
        assert!(world.resource::<MotionAudio>().active.is_empty());assert_eq!(world.resource::<Fleet>().all[&id].speed,5.);
        world.run_system_once(collect).unwrap();assert_eq!(world.resource::<AudioRequests>().queued(),before+n);
    }
    #[test]
    fn e87_wind_reifen_warning_sind_zustandsgebunden() {
        assert_eq!(wind_gain(0., false), 0.);
        assert_eq!(wind_gain(0.5, false), 0.);
        assert_eq!(tyre_gain(0.), 0.);
        assert!(wind_gain(25., false) > wind_gain(6., false));
        assert!(wind_gain(25., true) < wind_gain(25., false));
        assert!(tyre_gain(18.) > tyre_gain(4.));
        assert_eq!(reserve_stage(0.19, 1.), 1);
        assert_eq!(reserve_stage(0., 1.), 2);
        let vehicle = WarningSource::Vehicle(VehicleId(1));
        let mut state = WarningState::default();
        assert_eq!(state.transition(Some((vehicle, 0))), None);
        assert_eq!(state.transition(Some((vehicle, 1))), Some(1));
        assert_eq!(state.transition(Some((vehicle, 1))), None);
        assert_eq!(state.transition(Some((vehicle, 2))), Some(2));
        state = WarningState::default();
        assert_eq!(state.transition(Some((vehicle, 2))), None);
        assert_eq!(state.transition(Some((WarningSource::Jetpack, 2))), None);
    }
}
