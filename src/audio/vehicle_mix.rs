//! E67/E68: Fahrer, Helfer und Mitspieler nutzen dieselbe Klanginstanz je
//! replizierter Fahrzeug-ID. Kabine/Außen sowie Last/Schub weich überblendet.
use super::{
    engines::{EngineConfig, EngineState, drivetrain, file},
    events::AudioSet,
    mixer::{AudioRequests, Bus},
};
use crate::{
    balancing::Balancing,
    fx::speed::SpeedSample,
    session::{GameState, LocalPlayer, Players, RoundSetup, SnapshotEpoch, types::VehicleId},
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
    players: Res<Players>,
    local: Res<LocalPlayer>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    epoch: Option<Res<SnapshotEpoch>>,
    mut audio: ResMut<CarsAudio>,
    mut requests: ResMut<AudioRequests>,
) {
    let eye = camera
        .single()
        .map(|t| origin.absolute(t.translation))
        .unwrap_or(origin.0);
    let own = players.get(local.0).and_then(|p| p.vehicle);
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
    let dt = time.delta_secs().clamp(0.001, 0.10);
    // Entfernungsprüfung ausschließlich in absoluten Spielkoordinaten.
    // Verbindungswechsel/Fahrerwechsel ändert nicht die Objekt-ID.
    let mut list: Vec<_> = fleet
        .all
        .values()
        .filter_map(|v| {
            let distance = v.pos.distance(eye);
            let cabinet = own == Some(v.id);
            let audible = cabinet || distance < config.far_m as f64;
            audible.then_some((v, distance, cabinet))
        })
        .collect();
    list.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.total_cmp(&b.1)));
    list.truncate(config.max_vehicles);
    let mut active = BTreeSet::new();
    let mut alive = BTreeSet::new();
    for (v, distance, cabin) in list {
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
        let max_speed = if v.flying {
            v.settings(&bal)
                .flugtempo_m_pro_s
                .unwrap_or(v.max_speed(&bal))
        } else {
            v.max_speed(&bal)
        };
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
        if !reset && old.is_some_and(|was| was != running) {
            requests.one_shot(
                file(v.kind, if running { "start" } else { "stop" }, cabin),
                Bus::Machines,
                (!cabin).then_some(v.pos),
                profile.gain * 0.68,
                1.,
            );
        }
        if shifted && !reset {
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
            if gain <= 0.005 {
                return;
            }
            let key = format!("engine/{}/{layer}", v.id.0);
            active.insert(key.clone());
            if road {
                requests.drivetrain_loop(key, path, pos, gain, rate);
            } else {
                requests.looping(key, path, Bus::Machines, pos, gain, rate);
            }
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
        } else if close {
            let layers = engine.layers(profile);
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
                emit(
                    &format!("{layer}_outside"),
                    file(v.kind, layer, false),
                    base * layer_gain * weight * out_gain,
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
                    power * out_gain,
                    rate * doppler,
                    Some(v.pos + v.forward * 2.7),
                );
                emit(
                    "prop_cabin",
                    "audio/world/cessna_prop.wav".into(),
                    power * cabin_gain * 0.43,
                    rate,
                    None,
                );
            }
            if v.kind == VehicleKind::Hovercraft {
                emit(
                    "lift_outside",
                    "audio/engines/air/hovercraft_lift_outside.wav".into(),
                    engine.lift * base * out_gain,
                    (engine.rpm / profile.lift_ref).clamp(0.65, 1.25) * doppler,
                    outside_pos,
                );
                emit(
                    "lift_cabin",
                    "audio/engines/air/hovercraft_lift_cabin.wav".into(),
                    engine.lift * base * cabin_gain,
                    (engine.rpm / profile.lift_ref).clamp(0.65, 1.25),
                    None,
                );
            }
        } else {
            // Nur eine günstige Firing-Order-Schleife für entfernte Objekte,
            // statt mehrerer lokaler Perspektiven.
            let layers = engine.layers(profile);
            let (idx, (_, rate)) = layers
                .into_iter()
                .enumerate()
                .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .unwrap();
            let layer = ["idle", "load", "coast"][idx];
            emit(
                "far",
                file(v.kind, layer, false),
                base * 0.78,
                rate * doppler,
                outside_pos,
            );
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
