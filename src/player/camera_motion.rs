//! Lokaler, optionaler Bewegungskomfort. Niemals Änderung des physischen Spielzustands.
use crate::{
    balancing::Balancing,
    fx::speed::SpeedSample,
    input::{CameraMode, InputMode},
    player::jetpack::Jetpacks,
    preferences::Preferences,
    session::{LocalPlayer, Players, SnapshotEpoch},
    vehicles::fleet::Fleet,
    world_origin::MainCamera,
};
use bevy::prelude::*;

#[derive(Resource, Default)]
pub struct CameraMotion {
    phase: f64,
    pub offset_m: f64,
    spring: f64,
    fov: f32,
    epoch: u64,
    land_seq: Option<u32>,
    ignition_seq: Option<u32>,
    mode: Option<CameraMode>,
    last_probe: Option<f64>,
}
pub fn update(
    time: Res<Time>,
    values: Res<Balancing>,
    players: Res<Players>,
    me: Res<LocalPlayer>,
    mode: Res<CameraMode>,
    input: Res<InputMode>,
    epoch: Res<SnapshotEpoch>,
    prefs: Option<Res<Preferences>>,
    packs: Option<Res<Jetpacks>>,
    fleet: Option<Res<Fleet>>,
    mut state: ResMut<CameraMotion>,
    mut projection: Query<&mut Projection, With<MainCamera>>,
) {
    let base = prefs
        .as_ref()
        .map_or(60.0, |p| p.fov as f32)
        .clamp(50.0, 110.0)
        .to_radians();
    let reduced = prefs.as_ref().is_some_and(|p| p.reduced_motion);
    let player = players.get(me.0);
    let pack = packs.as_ref().and_then(|packs| packs.state(me.0));
    let ignition = pack.map(|p| p.ignition_seq);
    let walking =
        *mode == CameraMode::Walk && player.is_some_and(|p| p.connected && p.vehicle.is_none());
    let driving = matches!(*mode, CameraMode::Vehicle(id)
        if player.is_some_and(|p| p.connected && p.vehicle == Some(id))
           && fleet.as_ref().is_some_and(|f| f.all.contains_key(&id)));
    let active = (walking || driving) && *input == InputMode::Play && !reduced;
    let empty_fleet = Fleet::default();
    let sample = player
        .filter(|p| p.connected)
        .map(|p| SpeedSample::from_player(p, fleet.as_deref().unwrap_or(&empty_fleet), &values));
    let amount = prefs.as_ref().map_or(1., |p| p.speed_effects);
    let dt = time.delta_secs_f64().min(0.1);
    let blend = (1.0 - (-16.0 * dt).exp()) as f32;
    if state.epoch != epoch.0 || state.mode != Some(*mode) || !active {
        state.phase = 0.0;
        state.spring = 0.0;
        state.offset_m = 0.0;
        state.land_seq = player.map(|p| p.motion.land_seq);
        state.ignition_seq = ignition;
        state.epoch = epoch.0;
        state.mode = Some(*mode);
        state.fov = base;
    } else if walking && let Some(p) = player {
        let motion = &p.motion;
        if state.land_seq.is_some_and(|n| n != motion.land_seq) {
            state.spring = -(motion.land_speed_m_s * 0.008).min(0.045);
        }
        state.land_seq = Some(motion.land_seq);
        let thrust = pack.map_or(0.0, |p| if motion.grounded { 0.0 } else { p.thrust });
        if thrust > 0.0 && state.ignition_seq.is_some() && state.ignition_seq != ignition {
            state.spring = -0.026;
        }
        state.ignition_seq = ignition;
        let speed = motion.velocity.length();
        let stride = if motion.sprinting {
            values.bewegung.sprint_schrittweite_m
        } else {
            values.bewegung.schrittweite_m
        };
        if motion.grounded {
            state.phase = (state.phase + speed * dt / stride * std::f64::consts::TAU)
                .rem_euclid(std::f64::consts::TAU);
        }
        let bob = if motion.grounded {
            state.phase.sin() * 0.022 * (speed / values.bewegung.gehtempo_m_pro_s).clamp(0.0, 1.0)
        } else {
            0.0
        };
        state.spring *= (-13.0 * dt).exp();
        state.offset_m +=
            (bob + state.spring + 0.012 * f64::from(thrust) - state.offset_m) * f64::from(blend);
    } else {
        // Vehicle visuals have their own bounded spring effect. Do not bob
        // the chase camera like a walking player.
        state.offset_m = 0.;
        state.spring = 0.;
    }
    // A single writer for main-camera FOV: actual motion, not pressed key,
    // target speed, throttle or render-camera/free-flight velocity.
    let desired = base
        + if active {
            sample
                .map_or(0., |s| {
                    s.fov_bonus_deg(values.bewegung.gehtempo_m_pro_s, amount)
                })
                .to_radians()
        } else {
            0.
        };
    if state.fov <= 0. || !active || amount <= 0. {
        state.fov = base;
    } else {
        state.fov += (desired - state.fov) * (1. - (-6.5 * dt).exp()) as f32;
    }
    if std::env::var("LUNEX_AUDIO_PROBE").as_deref() == Ok("1") {
        let t = time.elapsed_secs_f64();
        if state.last_probe.is_none_or(|last| t - last >= 0.5) {
            state.last_probe = Some(t);
            info!(
                "motion-camera t={t:.3} mode={:?} speed={:.2} fov={:.2} base={:.2} intensity={:.2} reduced={}",
                *mode,
                sample.map_or(0., |s| s.speed),
                state.fov.to_degrees(),
                base.to_degrees(),
                amount,
                reduced
            );
        }
    }
    if let Ok(mut p) = projection.single_mut()
        && let Projection::Perspective(value) = &mut *p
    {
        value.fov = state.fov;
    }
}
