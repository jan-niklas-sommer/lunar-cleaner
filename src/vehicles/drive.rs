//! STUB – Umsetzung in E20.

use super::fleet::Vehicle;
use bevy::prelude::*;

/// Gemeinsame Bodenbewegung: lenkt nach `vehicle.intent`, beschleunigt weich bis
/// `max_speed` und folgt der Kugel. `altitude_m` ist die Höhe über dem Boden.
/// Setzt `last_pos`, `pos`, `forward` und `speed`.
#[allow(unused_variables)]
pub fn drive_surface(
    vehicle: &mut Vehicle,
    radius_m: f64,
    max_speed: f64,
    altitude_m: f64,
    dt: f64,
) {
}

pub struct DrivePlugin;

impl Plugin for DrivePlugin {
    fn build(&self, _app: &mut App) {}
}
