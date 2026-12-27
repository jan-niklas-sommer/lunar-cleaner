//! Lokaler, optionaler Bewegungskomfort. Niemals Änderung des physischen Spielzustands.
use crate::{
    balancing::Balancing,
    fx::speed::SpeedSample,
    input::{CameraMode, InputMode},
    player::jetpack::Jetpacks,
    preferences::Preferences,
    session::{LocalPlayer, Players, SnapshotEpoch},
    vehicles::{
        cockpit::CHASE_NEAR_M,
        drive::CockpitView,
        fleet::{Driver, Fleet},
    },
    world_origin::MainCamera,
};
use bevy::prelude::*;

/// Actual ordinary gameplay lens is current after this set. A deliberately
/// owned transactional strategy/photo view may take over later, never during
/// this set or by borrowing stale previous projection values.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CameraLensSet;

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
}

/// Only gameplay projection writer, deliberately scheduled AFTER the real
/// controller, F9/seat changes and DriveCameraSet. Walk bob stays in `update`.
/// Photo mode owns its separately gated local camera transaction; no fight.
pub(crate) fn apply_lens(
    state: Res<CameraMotion>,
    mode: Res<CameraMode>,
    input: Res<InputMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    fleet: Option<Res<Fleet>>,
    cockpit: Option<Res<CockpitView>>,
    prefs: Option<Res<Preferences>>,
    mut projection: Query<&mut Projection, With<MainCamera>>,
) {
    if *input == InputMode::Photo {
        return;
    }
    let Ok(mut p) = projection.single_mut() else {
        return;
    };
    let Projection::Perspective(value) = &mut *p else {
        return;
    };
    // Lens was verified against the actual loaded anchor and viewport this
    // frame. Do not retain near/FOV from an earlier owner or older snapshot.
    let lens = if let CameraMode::Vehicle(id) = *mode
        && players
            .get(local.0)
            .is_some_and(|s| s.connected && s.vehicle == Some(id))
        && fleet
            .as_ref()
            .and_then(|f| f.all.get(&id))
            .is_some_and(|v| v.driver == Some(Driver::Player(local.0)))
    {
        cockpit.as_ref().and_then(|c| c.lens_for(id))
    } else {
        None
    };
    if let Some(lens) = lens {
        value.fov = lens.fov_rad;
        value.near = lens.near_m;
    } else {
        let base = prefs
            .as_ref()
            .map_or(60., |p| p.fov)
            .clamp(50., 110.)
            .to_radians();
        value.fov = if state.mode == Some(*mode) && state.fov.is_finite() && state.fov > 0. {
            state.fov
        } else {
            base
        };
        value.near = CHASE_NEAR_M;
    }
}
/// Menu owns its preview FOV; only restore gameplay near-plane upon exit so
/// a previous cockpit cannot leak its close lens into the title scene.
pub(crate) fn restore_exterior_near(mut projection: Query<&mut Projection, With<MainCamera>>) {
    if let Ok(mut p) = projection.single_mut()
        && let Projection::Perspective(value) = &mut *p
    {
        value.near = CHASE_NEAR_M;
    }
}
