//! E67/E68: Fahrer, Helfer und Mitspieler nutzen dieselbe Klanginstanz je
//! replizierter Fahrzeug-ID. Kabine/Außen sowie Last/Schub weich überblendet.
use super::{
    engines::{EngineConfig, EngineState, drivetrain, file},
    events::AudioSet,
    mixer::{AudioRequests, Bus},
    virtualization::Importance,
};
use crate::{
    balancing::Balancing,
    fx::speed::SpeedSample,
    input::InputMode,
    net::sync::NetStatus,
    session::{GameState, LocalPlayer, Players, Role, RoundSetup, SnapshotEpoch, types::VehicleId},
    vehicles::{
        fleet::{Fleet, VehicleKind},
        gearbox::RoadGearboxes,
    },
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Resource, Default)]
struct CarsAudio {
    epoch: Option<u64>,
    running: BTreeMap<VehicleId, EngineState>,
    active: BTreeSet<String>,
}
fn config(mut c: ResMut<EngineConfig>) {
    *c = EngineConfig::load();
}
fn collect(
    time: Res<Time<Real>>,
    config: Res<EngineConfig>,
    bal: Res<Balancing>,
    fleet: Res<Fleet>,
    gearboxes: Option<Res<RoadGearboxes>>,
    powertrain:Option<Res<crate::vehicles::powertrain_parts::PowertrainState>>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    epoch: Option<Res<SnapshotEpoch>>,
    lifecycle:(Option<Res<Role>>,Option<Res<InputMode>>,Option<Res<NetStatus>>),
    mut audio: ResMut<CarsAudio>,
    mut requests: ResMut<AudioRequests>,
) {
    let eye = camera
        .single()
        .map(|t| origin.absolute(t.translation))
        .unwrap_or(origin.0);
    let own = players.get(local.0).filter(|p|p.connected).and_then(|p| p.vehicle);
    let epoch = epoch.as_ref().map_or(0, |e| e.0);
    let reset = audio.epoch != Some(epoch);
    if reset {
        for key in &audio.active {
            requests.stop(key.clone());
        }
        audio.active.clear();
        audio.running.clear();
        audio.epoch = Some(epoch);
    }
    let (role,mode,net)=lifecycle;
    if !super::world::confirmed_world_active(role.as_deref().copied().unwrap_or(Role::Solo),mode.as_deref().copied(),net.as_deref()){
        // host_lost intentionally keeps the last Fleet snapshot visible. It
        // is not a live engine anymore. Stop only our existing voice keys;
        // no synthetic ignition/stop sound or replayed shift on resume.
        for key in std::mem::take(&mut audio.active){requests.stop(key);}
        audio.running.clear();return;
    }
    let dt = time.delta_secs().clamp(0.001, 0.10);
    // Entfernungsprüfung ausschließlich in absoluten Spielkoordinaten.
    // Verbindungswechsel/Fahrerwechsel ändert nicht die Objekt-ID.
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
    // Only the configured nearby active engines are audible candidates.
    // The logical RPM/gear/phase updates below cover the entire real fleet,
    // including vehicles that missed this list. Parked cars don't displace
    // running engines in the audible candidate set.
    let mut selectable: Vec<_> = fleet
        .all
        .values()
        .filter_map(|v| {
            let d = v.pos.distance(eye);
            let imp = importance(v.id);
            ((imp == Importance::Own || d < config.far_m as f64)
                && (v.capacity(&bal) <= 0. || v.energy > 0.)
                && (v.driver.is_some() || v.speed.abs() > 0.15)
                && config.profile.contains_key(v.kind.key()))
            .then_some((v.id, imp, d))
        })
        .collect();
    selectable.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.total_cmp(&b.2)).then(a.0.cmp(&b.0)));
    let protected = selectable
        .iter()
        .filter(|v| v.1 != Importance::Ordinary)
        .count();
    let audible: BTreeSet<_> = selectable
        .iter()
        .take(config.max_vehicles.max(protected))
        .map(|v| v.0)
        .collect();
    let mut active = BTreeSet::new();
    let mut alive = BTreeSet::new();
    for v in fleet.all.values() {
        let distance = v.pos.distance(eye);
        let imp = importance(v.id);
        let cabin = own == Some(v.id);
        let selected = audible.contains(&v.id);
        let audible_now = cabin || distance < config.far_m as f64;
        alive.insert(v.id);
        let Some(profile) = config.profile.get(v.kind.key()) else {
            continue;
        };
        let has_driver = v.driver.is_some();
        let has_energy = v.capacity(&bal) <= 0. || v.energy > 0.;
        let running = has_energy && (has_driver || v.speed.abs() > 0.15);
        let old = audio.running.get(&v.id).map(|p| p.active);
        // Eine erstmalig sichtbare laufende Maschine ist kein bestätigter
        // Motorstart. Nach Rejoin/Wechsel kein alter Startimpuls.
        let engine = audio.running.entry(v.id).or_insert_with(|| {
            EngineState::new(
                profile,
                running,
                v.speed.abs() as f32,
                distance,
                cabin,
                v.flying,
            )
        });
        let throttle = v.intent.throttle;
        let motion = SpeedSample::from_vehicle(v, &bal);
        let max_speed=v.max_speed_upgraded(&bal,powertrain.as_deref()).unwrap_or(0.);
        let max_speed=if v.flying{v.flight_speed_upgraded(&bal,powertrain.as_deref()).unwrap_or(None).unwrap_or(max_speed)}else{max_speed};
        let road = drivetrain::bands(v.kind).is_some();
        let telemetry = gearboxes.as_ref().and_then(|g| g.get(v.id));
        let shifted = engine.update(
            profile,
            v.kind,
            motion.speed as f32,
            max_speed as f32,
            throttle,
            running,
            has_driver,
            cabin,
            v.flying,
            distance,
            config.doppler && !cabin,
            dt,
            telemetry,
        );
        if !reset
            && audible_now
            && (selected || old == Some(true) && !running)
            && old.is_some_and(|was| was != running)
        {
            requests.one_shot(
                file(v.kind, if running { "start" } else { "stop" }, cabin),
                Bus::Machines,
                (!cabin).then_some(v.pos),
                profile.gain * 0.68,
                1.,
            );
        }
        if shifted && !reset && selected && audible_now {
            // Exactly once per new confirmed E85 sequence, regardless of
            // packet count, frame rate, driver/helper or gear direction.
            requests.one_shot(
                file(v.kind, "shift", cabin),
                Bus::Machines,
                (!cabin).then_some(v.pos + v.forward * 0.35),
                profile.gain * 0.62,
                1.,
            );
            if std::env::var("LUNEX_AUDIO_PROBE").as_deref() == Ok("1") {
                if let Some(t) = telemetry {
                    info!(
                        "road-audio shift id={} kind={} seq={} gear={} target={} rpm={:.1} load={:.3} remaining={:.3} t={:.3}",
                        v.id.0,
                        v.kind.key(),
                        t.shift_seq,
                        t.gear,
                        t.target_gear,
                        t.rpm,
                        t.load,
                        t.shift_remaining_s,
                        time.elapsed_secs_f64()
                    );
                }
            }
        }
        let base = engine.envelope * profile.gain;
        if base <= 0.003 {
            continue;
        }
        let mut emit = |layer: &str, path: String, gain: f32, rate: f32, pos: Option<DVec3>| {
            let key = format!("engine/{}/{layer}", v.id.0);
            active.insert(key.clone());
            requests.virtual_loop(
                key,
                path,
                Bus::Machines,
                pos,
                if selected { gain } else { 0. },
                rate,
                imp,
                road,
                Some(config.far_m as f64),
            );
        };
        let close = distance < config.near_m as f64 || cabin || engine.cabin > 0.04;
        let cabin_gain = engine.cabin;
        let out_gain = 1. - cabin_gain;
        let outside_pos = Some(v.pos);
        let doppler = engine.doppler;
        if let Some(mut layers) = drivetrain::layers(v.kind, engine.rpm, engine.load) {
            // Both neighbouring RPM bands have the SAME effective RPM.
            // Separate loaded/coasting Firing Order clips change material/
            // intake and exhaust character, not just volume. A normal
            // listener hears the engine spatially; driver hears cabin.
            if !close {
                // Far objects use their two strongest components, retaining
                // stable per-asset keys and normal mixer retirement fades.
                layers.sort_by(|a, b| b.gain.total_cmp(&a.gain));
                let sum = (layers[0].gain + layers[1].gain).max(0.001);
                layers[0].gain /= sum;
                layers[1].gain /= sum;
                layers[2].gain = 0.;
                layers[3].gain = 0.;
            }
            for layer in layers {
                let key = layer.key();
                let source = if layer.loaded {
                    v.pos + v.forward * 1.5
                } else {
                    v.pos - v.forward * 1.7
                };
                emit(
                    &format!("road_{key}_outside"),
                    file(v.kind, &key, false),
                    base * layer.gain * out_gain * if close { 1. } else { 0.8 },
                    layer.rate * doppler,
                    Some(source),
                );
                emit(
                    &format!("road_{key}_cabin"),
                    file(v.kind, &key, true),
                    base * layer.gain * cabin_gain,
                    layer.rate,
                    None,
                );
            }
        } else if v.kind == VehicleKind::Raumschiff {
            // Eigenständige Flug- und Schwebebetriebsprofile. Schnelle
            // Moduswechsel setzen die laufende Kreuzblende fort.
            for (layer, w) in [("hover", 1. - engine.flight), ("flight", engine.flight)] {
                let reference = if layer == "hover" {
                    profile.hover_ref
                } else {
                    profile.flight_ref
                };
                let rate = (engine.rpm / reference).clamp(0.68, 1.8);
                emit(
                    &format!("{layer}_outside"),
                    file(v.kind, layer, false),
                    base * w * out_gain,
                    rate * doppler,
                    outside_pos,
                );
                emit(
                    &format!("{layer}_cabin"),
                    file(v.kind, layer, true),
                    base * w * cabin_gain,
                    rate,
                    None,
                );
            }
        } else {
            let layers = engine.layers(profile);
            let strongest = layers
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .map_or(0, |(i, _)| i);
            // Außenpositionen für Zug/Ansaugung bzw. Leerlauf/Schub auf
            // unterschiedlichen Seiten des Fahrzeugs; Kabine ist mittig.
            let intake = Some(v.pos + v.forward * 1.6);
            let exhaust = Some(v.pos - v.forward * 1.9);
            let layer_gain = if v.kind == VehicleKind::Cessna {
                0.82
            } else {
                1.
            };
            for (i, (layer, (weight, rate))) in ["idle", "load", "coast"]
                .into_iter()
                .zip(layers)
                .enumerate()
            {
                let outside = if i == 1 { intake } else { exhaust };
                let audible_weight = if close {
                    layer_gain * weight
                } else if i == strongest {
                    0.78
                } else {
                    0.
                };
                emit(
                    &format!("{layer}_outside"),
                    file(v.kind, layer, false),
                    base * audible_weight * out_gain,
                    rate * doppler,
                    outside,
                );
                emit(
                    &format!("{layer}_cabin"),
                    file(v.kind, layer, true),
                    base * layer_gain * weight * cabin_gain,
                    rate,
                    None,
                );
            }
            if v.kind == VehicleKind::Cessna {
                // Eigener Blattimpuls: 2 Blatt bei 2250/min = 75 Hz im
                // Referenzclip. Drehzahl und Blattzahl skalieren die Frequenz.
                let rate = (engine.rpm / profile.prop_ref * profile.blade_count as f32 / 2.)
                    .clamp(0.4, 2.1);
                let power = (0.24 + engine.load * 0.22).min(0.5) * base;
                emit(
                    "prop_outside",
                    "audio/world/cessna_prop.wav".into(),
                    if close { power * out_gain } else { 0. },
                    rate * doppler,
                    Some(v.pos + v.forward * 2.7),
                );
                emit(
                    "prop_cabin",
                    "audio/world/cessna_prop.wav".into(),
                    if close { power * cabin_gain * 0.43 } else { 0. },
                    rate,
                    None,
                );
            }
            if v.kind == VehicleKind::Hovercraft {
                emit(
                    "lift_outside",
                    "audio/engines/air/hovercraft_lift_outside.wav".into(),
                    if close {
                        engine.lift * base * out_gain
                    } else {
                        0.
                    },
                    (engine.rpm / profile.lift_ref).clamp(0.65, 1.25) * doppler,
                    outside_pos,
                );
                emit(
                    "lift_cabin",
                    "audio/engines/air/hovercraft_lift_cabin.wav".into(),
                    if close {
                        engine.lift * base * cabin_gain
                    } else {
                        0.
                    },
                    (engine.rpm / profile.lift_ref).clamp(0.65, 1.25),
                    None,
                );
            }
        }
    }
    for k in audio.active.difference(&active) {
        requests.stop(k.clone());
    }
    audio.active = active;
    audio.running.retain(|id, _| alive.contains(id));
}
pub struct VehicleAudioPlugin;
impl Plugin for VehicleAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CarsAudio>()
            .init_resource::<EngineConfig>()
            .add_systems(Startup, config)
            .add_systems(RoundSetup, |mut s: ResMut<CarsAudio>| *s = default())
            .add_systems(
                Update,
                collect
                    .in_set(AudioSet::Collect)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
mod lifecycle_tests{
    use super::*;
    use crate::{session::types::{PlayerId,PlayerPose,DriveIntent},vehicles::fleet::{Driver,Vehicle}};
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn e51_existing_engine_collector_stops_on_actual_guest_loss_with_visible_fleet(){
        let mut world=World::new();let id=VehicleId(7);let pos=DVec3::Y*1000.;
        let mut players=Players::default();players.join(PlayerId::HOST,PlayerPose{pos,look:DVec3::X});players.get_mut(PlayerId::HOST).unwrap().vehicle=Some(id);
        players.join(PlayerId::GUEST,PlayerPose{pos:pos+DVec3::X*4.,look:DVec3::X});
        let mut fleet=Fleet::default();fleet.all.insert(id,Vehicle{id,kind:VehicleKind::GKlasse,pos,last_pos:pos,forward:DVec3::X,speed:5.,breite_stufe:0,tempo_stufe:0,driver:Some(Driver::Player(PlayerId::HOST)),intent:DriveIntent::default(),energy:20.,working:false,flying:false});
        world.insert_resource(players);world.insert_resource(fleet);world.insert_resource(LocalPlayer(PlayerId::GUEST));world.insert_resource(WorldOrigin(pos));
        world.insert_resource(Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap());
        world.init_resource::<Time<Real>>();world.init_resource::<EngineConfig>();world.init_resource::<CarsAudio>();world.init_resource::<AudioRequests>();world.init_resource::<SnapshotEpoch>();
        world.insert_resource(Role::Guest);world.insert_resource(InputMode::Play);world.insert_resource(NetStatus::Connected);
        world.run_system_once(collect).unwrap();let n=world.resource::<CarsAudio>().active.len();assert!(n>0);
        let before=world.resource::<AudioRequests>().queued();
        world.insert_resource(NetStatus::Lost("fixture".into()));world.insert_resource(InputMode::Menu);
        for p in &mut world.resource_mut::<Players>().0{p.connected=false;}
        world.run_system_once(collect).unwrap();assert_eq!(world.resource::<AudioRequests>().queued(),before+n);
        assert!(world.resource::<CarsAudio>().active.is_empty());assert!(world.resource::<CarsAudio>().running.is_empty());
        assert_eq!(world.resource::<Fleet>().all[&id].speed,5.);
        world.run_system_once(collect).unwrap();assert_eq!(world.resource::<AudioRequests>().queued(),before+n);
    }
}
