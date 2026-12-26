//! Lokaler, optionaler Bewegungskomfort. Niemals Änderung des physischen Spielzustands.
use crate::{
    balancing::Balancing,
    input::{CameraMode, InputMode},
    preferences::Preferences,
    session::{LocalPlayer, Players, SnapshotEpoch},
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
    let active = *mode == CameraMode::Walk
        && *input == InputMode::Play
        && player.is_some_and(|p| p.connected && p.vehicle.is_none())
        && !reduced;
    let dt = time.delta_secs_f64().min(0.1);
    let blend = (1.0 - (-16.0 * dt).exp()) as f32;
    if state.epoch != epoch.0 || !active {
        state.phase = 0.0;
        state.spring = 0.0;
        state.offset_m = 0.0;
        state.land_seq = player.map(|p| p.motion.land_seq);
        state.epoch = epoch.0;
        state.fov = base;
    } else if let Some(p) = player {
        let motion = &p.motion;
        if state.land_seq.is_some_and(|n| n != motion.land_seq) {
            state.spring = -(motion.land_speed_m_s * 0.008).min(0.045);
        }
        state.land_seq = Some(motion.land_seq);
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
        state.offset_m += (bob + state.spring - state.offset_m) * f64::from(blend);
        let desired = base
            + if motion.sprinting {
                6.0_f32.to_radians()
            } else {
                0.0
            };
        if state.fov <= 0.0 {
            state.fov = base;
        }
        state.fov += (desired - state.fov) * blend;
    }
    if let Ok(mut p) = projection.single_mut()
        && let Projection::Perspective(value) = &mut *p
    {
        value.fov = state.fov;
    }
}
