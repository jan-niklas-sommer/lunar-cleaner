//! Radiale Flugbahn: Spielschwerkraft und optionaler fiktiver Jetpackschub.
use crate::{balancing::MovementSettings, session::types::MotionState};

/// Gewöhnlicher Sprung ohne Zusatzschub, verwendet auch von den Bewegungstests.
pub fn step(
    height: f64,
    motion: &mut MotionState,
    buffer: &mut f64,
    dt: f64,
    values: &MovementSettings,
) -> f64 {
    step_with_boost(height, motion, buffer, dt, values, 0.0)
}

/// Analytische Höhenintegration relativ zur aktuellen begehbaren Oberfläche.
/// Positiver Schub wird nur vom autoritativen Spiel-Loop geliefert.
pub fn step_with_boost(
    height: f64,
    motion: &mut MotionState,
    buffer: &mut f64,
    dt: f64,
    values: &MovementSettings,
    boost: f64,
) -> f64 {
    let mut height = height.max(0.0);
    if motion.grounded {
        height = 0.0;
        if *buffer > 0.0 {
            motion.vertical_m_s =
                (2.0 * values.schwerkraft_m_pro_s2 * values.sprung_hoehe_m).sqrt();
            motion.grounded = false;
            motion.jump_seq = motion.jump_seq.wrapping_add(1);
            *buffer = 0.0;
        }
    }
    if !motion.grounded {
        let v = motion.vertical_m_s;
        let g = values.schwerkraft_m_pro_s2 - boost;
        let next = height + v * dt - 0.5 * g * dt * dt;
        motion.vertical_m_s = v - g * dt;
        if next <= 0.0 {
            // Tatsächliche Aufprallgeschwindigkeit, unabhängig vom Tick-Rest.
            // Auch bei abgefangenem Sinkflug bleibt der Kontakt deterministisch.
            motion.land_speed_m_s = (v * v + 2.0 * g * height).max(0.0).sqrt();
            let impact = if g.abs() > 1e-10 {
                (v + motion.land_speed_m_s) / g
            } else if v < -1e-10 {
                height / -v
            } else {
                0.0
            };
            motion.vertical_m_s = 0.0;
            motion.grounded = true;
            motion.land_seq = motion.land_seq.wrapping_add(1);
            height = 0.0;
            // Puffer bis kurz nach der Landung gültig halten: der Folgetick
            // löst ihn aus, wenn die Flanke noch innerhalb der Frist lag.
            if *buffer > 0.0 && *buffer >= impact.clamp(0.0, dt) {
                *buffer = (*buffer - dt).max(f64::EPSILON);
                return height;
            }
        } else {
            height = next;
        }
    }
    *buffer = (*buffer - dt).max(0.0);
    height
}
