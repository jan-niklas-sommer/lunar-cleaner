//! E85: fahrzeugspezifischer Antrieb auf der Kugel. Motor, Übersetzung,
//! Roll-/Luftwiderstand und Schaltunterbrechung erzeugen das wirkliche Tempo.
//! Nur der Host simuliert; HUD/Klang/Gast lesen denselben Telemetriestand.
use std::collections::BTreeMap;

use crate::{
    balancing::{Balancing, RoadSettings},
    session::{ReplicateAppExt, SimSet, TICK_HZ, types::VehicleId},
    vehicles::fleet::{Driver, Fleet, Vehicle, VehicleKind},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

const STOP_M_S: f64 = 0.035; // numerischer Stillstand, keine Spielgeschwindigkeit

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoadTelemetry {
    /// -1 Rückwärts, 0 Neutral, 1..=6 Vorwärts.
    pub gear: i8,
    pub target_gear: i8,
    pub rpm: f32,
    /// Tatsächlich übertragener Zugkraftanteil 0..1. Null in der Schaltpause.
    pub load: f32,
    pub speed_m_s: f32,
    /// Erhöht sich genau beim Beginn eines Schaltvorganges (nicht je Paket).
    pub shift_seq: u32,
    pub shift_remaining_s: f32,
    /// Gemerkte Hysterese; rein flüchtiger Host-Zustand.
    hold_remaining_s: f32,
    last_request: f32,
    kickdown_pending: bool,
}
impl RoadTelemetry {
    pub fn shifting(&self) -> bool {
        self.shift_remaining_s > 0.0
    }

    /// Alte Saves enthalten bereits das Tempo, aber noch kein Getriebe.
    /// Bei der ersten Simulation den passenden Gang aus wirklichem Tempo ableiten;
    /// kein Start im ersten Gang bei hoher Fahrt, keine Änderung des gespeicherten Tempos.
    fn restore(speed: f64, occupied: bool, cap: f64, p: &RoadSettings) -> Self {
        let gear = if speed < -STOP_M_S {
            -1
        } else if speed > STOP_M_S {
            (1..=6)
                .find(|&g| wheel_rpm(speed, g, cap, p) <= p.hochschalten_rpm)
                .unwrap_or(6)
        } else {
            0
        };
        let rpm = if occupied || gear != 0 {
            wheel_rpm(speed, gear, cap, p).clamp(p.leerlauf_rpm, p.max_rpm) as f32
        } else {
            0.0
        };
        Self {
            gear,
            target_gear: gear,
            rpm,
            speed_m_s: speed as f32,
            ..default()
        }
    }

    fn begin_shift(&mut self, to: i8, p: &RoadSettings) {
        if self.gear == to || self.shifting() {
            return;
        }
        self.target_gear = to;
        self.shift_remaining_s = p.schaltpause_s as f32;
        self.shift_seq = self.shift_seq.wrapping_add(1);
        self.load = 0.0;
    }

    fn update_rpm(&mut self, target: f64, dt: f64, p: &RoadSettings) {
        let next =
            self.rpm as f64 + (target - self.rpm as f64) * (1.0 - (-dt / p.rpm_reaktion_s).exp());
        self.rpm = if (next - target).abs() < 0.25 {
            target as f32
        } else {
            next as f32
        };
    }

    /// Eine kurze Unterintegration. Vorzeichenwechsel bremst zunächst bis
    /// Stillstand, dann wird mechanisch die andere Fahrstufe gewählt.
    #[allow(clippy::too_many_arguments)]
    fn substep(
        &mut self,
        speed: f64,
        raw: f64,
        helper: bool,
        occupied: bool,
        cap: f64,
        p: &RoadSettings,
        gravity: f64,
        dt: f64,
    ) -> f64 {
        let request = if occupied { raw.clamp(-1.0, 1.0) } else { 0.0 };
        if request.abs() >= p.kickdown_last && (self.last_request as f64).abs() < p.kickdown_last {
            self.kickdown_pending = true;
        } else if request.abs() < p.kickdown_last {
            self.kickdown_pending = false;
        }
        self.last_request = request as f32;

        self.hold_remaining_s = (self.hold_remaining_s - dt as f32).max(0.0);
        let was_shifting = self.shifting();
        if was_shifting {
            self.shift_remaining_s = (self.shift_remaining_s - dt as f32).max(0.0);
            if self.shift_remaining_s <= 1e-5 {
                self.shift_remaining_s = 0.0;
                self.gear = self.target_gear;
                self.hold_remaining_s = p.gang_halten_s as f32;
            }
        }
        let speed = if speed.abs() < STOP_M_S { 0.0 } else { speed };
        if !occupied && speed == 0.0 {
            self.gear = 0;
            self.target_gear = 0;
            self.shift_remaining_s = 0.0;
            self.hold_remaining_s = 0.0;
            self.kickdown_pending = false;
            self.load = 0.0;
            self.update_rpm(0.0, dt, p);
            self.speed_m_s = 0.0;
            return 0.0;
        }

        // Der bisherige Helfer-Pilot liefert einen Zieltempoanteil, nicht
        // eine Fahrpedalstellung. Er regelt dasselbe physische Fahrzeug.
        let pedal = if helper {
            helper_pedal(speed, request, cap, self.gear, p, gravity)
        } else {
            request
        };
        let direction = if request > 1e-5 {
            1
        } else if request < -1e-5 {
            -1
        } else {
            0
        };
        let sign = if speed > 0.0 {
            1
        } else if speed < 0.0 {
            -1
        } else {
            0
        };
        let braking = sign != 0 && pedal * (sign as f64) < -1e-5;

        if !self.shifting() {
            if speed == 0.0 && direction != 0 && (self.gear == 0 || self.gear.signum() != direction)
            {
                self.begin_shift(direction, p);
                self.kickdown_pending = false;
            } else if speed > 0.0 && self.gear > 0 && self.hold_remaining_s == 0.0 && !braking {
                let mech = wheel_rpm(speed, self.gear, cap, p);
                // Teillast schaltet früher, aber die abfallende Drehzahl
                // muss deutlich über der Rückschaltgrenze bleiben.
                let middle = (p.hochschalten_rpm + p.runterschalten_rpm) * 0.5;
                let up = middle + (p.hochschalten_rpm - middle) * request.abs();
                let lower_ok = self.gear > 1
                    && wheel_rpm(speed, self.gear - 1, cap, p)
                        < up - (p.hochschalten_rpm - p.runterschalten_rpm) * 0.12;
                if self.gear < 6 && mech >= up && request >= 0.0 {
                    self.begin_shift(self.gear + 1, p);
                    self.kickdown_pending = false;
                } else if lower_ok && (mech < p.runterschalten_rpm || self.kickdown_pending) {
                    self.begin_shift(self.gear - 1, p);
                    self.kickdown_pending = false;
                }
            } else if self.gear == 0 && sign != 0 {
                // Schutz nach einem wiederhergestellten Zustand.
                self.gear = if sign < 0 { -1 } else { 1 };
                self.target_gear = self.gear;
            }
        }

        // Der sichtbare Drehzahlabfall während des Schaltens folgt dem Zielgang.
        // Ein arbeitender Wandler lässt den Motor beim Anfahren über Leerlauf laufen.
        let gear_for_rpm = if self.shifting() {
            self.target_gear
        } else {
            self.gear
        };
        let mechanical = wheel_rpm(speed, gear_for_rpm, cap, p);
        let launch = p.leerlauf_rpm + (p.drehmoment_rpm[1] - p.leerlauf_rpm) * pedal.abs();
        let rpm_target = if self.shifting() || braking {
            mechanical.max(p.leerlauf_rpm)
        } else {
            mechanical.max(if pedal.abs() > 1e-5 {
                launch
            } else {
                p.leerlauf_rpm
            })
        };
        self.update_rpm(rpm_target.clamp(p.leerlauf_rpm, p.max_rpm), dt, p);

        let resistance = rolling_drag(speed, p, gravity);
        let mag = speed.abs();
        let mut next;
        self.load = 0.0;
        if braking {
            // Entgegengesetzte Taste ist zuerst Betriebsbremse, nie Gegenmoment
            // über den Nullpunkt; das Umschalten erfolgt im nächsten Teil-Tick.
            let deceleration = p.brems_m_pro_s2 * pedal.abs() + resistance / p.masse_kg;
            next = sign as f64 * (mag - deceleration * dt).max(0.0);
        } else if self.shifting() || was_shifting || self.gear == 0 {
            next = sign as f64 * (mag - resistance / p.masse_kg * dt).max(0.0);
        } else if pedal.abs() < 1e-5 || pedal.signum() != self.gear.signum() as f64 {
            let engine_drag =
                p.motorbremse_m_pro_s2 * (mechanical / p.hochschalten_rpm).clamp(0.0, 1.0);
            next = sign as f64 * (mag - (resistance / p.masse_kg + engine_drag) * dt).max(0.0);
        } else {
            let max_force = wheel_force(self.rpm as f64, self.gear, cap, p);
            let limit = if self.gear < 0 {
                p.rueckwaerts_max_m_pro_s.min(cap)
            } else {
                cap
            };
            let wanted = max_force * pedal.abs();
            // Drehzahl-/Tempobegrenzer überträgt nur so viel Zugkraft wie
            // benötigt wird. Kein künstliches Tempo bei ungenügendem Drehmoment.
            let governor = (resistance + p.masse_kg * (limit - mag).max(0.0) / dt).max(0.0);
            let transmitted = wanted.min(governor);
            let acceleration =
                ((transmitted - resistance) / p.masse_kg).min(p.zugkraft_limit_m_pro_s2);
            let new_mag = (mag + acceleration * dt).clamp(0.0, limit);
            next = self.gear.signum() as f64 * new_mag;
            self.load = if max_force > 0.0 {
                (transmitted / max_force).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
        }
        if next.abs() < STOP_M_S && (braking || pedal.abs() < 1e-5) {
            next = 0.0;
        }
        self.speed_m_s = next as f32;
        next
    }

    /// Trapezintegration der Strecke; Teil-Ticks bleiben auch beim direkten
    /// Aufruf mit großem dt kleiner als ein normaler 30-Hz-Festschritt.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn advance(
        &mut self,
        mut speed: f64,
        throttle: f64,
        helper: bool,
        occupied: bool,
        cap: f64,
        p: &RoadSettings,
        gravity: f64,
        dt: f64,
    ) -> (f64, f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return (speed, 0.0);
        }
        let steps = (dt * TICK_HZ).ceil().clamp(1.0, 120.0) as u32;
        let sub = dt / steps as f64;
        let mut distance = 0.0;
        for _ in 0..steps {
            let next = self.substep(speed, throttle, helper, occupied, cap, p, gravity, sub);
            distance += (speed + next) * 0.5 * sub;
            speed = next;
        }
        (speed, distance)
    }
}

fn ratio(gear: i8, cap: f64, p: &RoadSettings) -> f64 {
    let transmission = if gear < 0 {
        p.rueckwaerts
    } else if gear > 0 {
        p.gaenge[(gear - 1).clamp(0, 5) as usize]
    } else {
        0.0
    };
    transmission * p.achse * p.referenztempo_m_pro_s / cap.max(0.01)
}
fn wheel_rpm(speed: f64, gear: i8, cap: f64, p: &RoadSettings) -> f64 {
    speed.abs() / p.rad_radius_m * ratio(gear, cap, p) * 60.0 / std::f64::consts::TAU
}
fn torque_nm(rpm: f64, p: &RoadSettings) -> f64 {
    if rpm <= p.drehmoment_rpm[0] {
        return p.drehmoment_nm[0];
    }
    for i in 0..3 {
        let (a, b) = (p.drehmoment_rpm[i], p.drehmoment_rpm[i + 1]);
        if rpm <= b {
            let t = (rpm - a) / (b - a);
            return p.drehmoment_nm[i] + t * (p.drehmoment_nm[i + 1] - p.drehmoment_nm[i]);
        }
    }
    p.drehmoment_nm[3]
}
fn wheel_force(rpm: f64, gear: i8, cap: f64, p: &RoadSettings) -> f64 {
    // Radkraft am Reifen, begrenzt auf die für die Spielwelt eingestellte Haftung.
    (torque_nm(rpm, p) * ratio(gear, cap, p) * p.wirkungsgrad / p.rad_radius_m)
        .min(p.masse_kg * p.zugkraft_limit_m_pro_s2)
}
fn rolling_drag(speed: f64, p: &RoadSettings, gravity: f64) -> f64 {
    p.masse_kg * gravity * p.rollkoeffizient + p.luftwiderstand_n_pro_mps2 * speed.powi(2)
}
fn helper_pedal(
    speed: f64,
    request: f64,
    cap: f64,
    gear: i8,
    p: &RoadSettings,
    gravity: f64,
) -> f64 {
    let target = if request >= 0.0 {
        request * cap
    } else {
        request * p.rueckwaerts_max_m_pro_s.min(cap)
    };
    if target.abs() < STOP_M_S && speed.abs() < STOP_M_S {
        return 0.0;
    }
    let response = (p.gang_halten_s + p.rpm_reaktion_s).max(0.1);
    let error = (target - speed) / response;
    let desired_sign = if target.abs() < STOP_M_S {
        0.0
    } else {
        target.signum()
    };
    if speed.abs() >= STOP_M_S && error * speed < 0.0 {
        return (error / p.brems_m_pro_s2).clamp(-1.0, 1.0);
    }
    if desired_sign == 0.0 {
        return 0.0;
    }
    let rpm = wheel_rpm(speed, gear, cap, p).max(p.drehmoment_rpm[1]);
    let g = if gear.signum() as f64 == desired_sign && gear != 0 {
        gear
    } else {
        desired_sign as i8
    };
    let available = wheel_force(rpm, g, cap, p).max(1.0);
    let needed = (p.masse_kg * error.abs() + rolling_drag(speed, p, gravity)) / available;
    (desired_sign * needed).clamp(-1.0, 1.0)
}

/// Nur Straßenfahrzeuge; der gesamte Stand wird aus dem Host repliziert,
/// aber beim Laden eines Spielstands aus dem vorhandenen Tempo rekonstruiert.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoadGearboxes(pub BTreeMap<VehicleId, RoadTelemetry>);
impl RoadGearboxes {
    pub fn get(&self, id: VehicleId) -> Option<&RoadTelemetry> {
        self.0.get(&id)
    }

    /// The terrain accepted a shorter/stopped motion after the torque step.
    /// Keep confirmed road velocity and engaged wheel RPM coherent for UI/audio.
    pub(crate) fn contact_speed(&mut self, v: &Vehicle, values: &Balancing) -> bool {
        self.contact_speed_upgraded(v,values,None).expect("validated legacy road settings")
    }
    pub(crate) fn contact_speed_upgraded(&mut self,v:&Vehicle,values:&Balancing,parts:Option<&super::powertrain_parts::PowertrainState>)->Result<bool,String>{
        let cap=v.max_speed_upgraded(values,parts)?;
        let p=v.road_settings_upgraded(values,parts)?.ok_or("E132 missing road settings")?;
        let Some(state) = self.0.get_mut(&v.id) else {
            return Ok(false);
        };
        let speed = v.speed as f32;
        if state.speed_m_s == speed {
            return Ok(false);
        }
        state.speed_m_s = speed;
        if !state.shifting() && state.gear != 0 {
            state.rpm = wheel_rpm(v.speed, state.gear, cap, &p)
                .clamp(p.leerlauf_rpm, p.max_rpm) as f32;
        }
        Ok(true)
    }

    pub(crate) fn step(&mut self, v: &Vehicle, values: &Balancing, dt: f64) -> (f64, f64, bool) {
        self.step_upgraded(v,values,None,dt).expect("validated legacy road settings")
    }
    pub(crate) fn step_upgraded(&mut self,v:&Vehicle,values:&Balancing,parts:Option<&super::powertrain_parts::PowertrainState>,dt:f64)->Result<(f64,f64,bool),String>{
        let cap=v.max_speed_upgraded(values,parts)?;
        let p=v.road_settings_upgraded(values,parts)?.ok_or("E132 missing road settings")?;
        let occupied = v.driver.is_some();
        let old = self.0.get(&v.id).copied();
        let mut state = old.unwrap_or_else(|| RoadTelemetry::restore(v.speed, occupied, cap, &p));
        let (speed, distance) = state.advance(
            v.speed,
            v.intent.throttle as f64,
            v.driver == Some(Driver::Helper),
            occupied,
            cap,
            &p,
            values.bewegung.schwerkraft_m_pro_s2,
            dt,
        );
        let changed = old != Some(state);
        if changed {
            self.0.insert(v.id, state);
        }
        Ok((speed, distance, changed))
    }
}
pub struct GearboxPlugin;
impl Plugin for GearboxPlugin {
    fn build(&self, app: &mut App) {
        app.replicate_transient::<RoadGearboxes>("strassenantrieb")
            .add_systems(FixedUpdate, prune_removed.in_set(SimSet::AfterThaw));
    }
}
fn prune_removed(fleet: Res<Fleet>, mut boxes: ResMut<RoadGearboxes>) {
    let before = boxes.0.len();
    boxes.bypass_change_detection().0.retain(|id, _| {
        fleet
            .all
            .get(id)
            .is_some_and(|v| matches!(v.kind, VehicleKind::GKlasse | VehicleKind::Unimog))
    });
    if boxes.0.len() != before {
        boxes.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn values() -> Balancing {
        Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap()
    }
    fn legacy(cap: f64) -> (f64, f64) {
        let dt = 1.0 / TICK_HZ;
        let mut speed = 0.0;
        let mut t = 0.0;
        while speed < cap * 0.99 {
            speed = (speed + cap / 1.8 * dt).min(cap);
            t += dt;
        }
        speed = cap;
        let mut distance = 0.0;
        while speed > 0.0 {
            speed = (speed - cap / 0.7 * dt).max(0.0);
            distance += speed * dt;
        }
        (t, distance)
    }
    #[test]
    fn gears_and_brakes_all_stages() {
        let b = values();
        let dt = 1.0 / TICK_HZ;
        let g = b.bewegung.schwerkraft_m_pro_s2;
        for (key, old_caps) in [
            ("g_klasse", [12., 15., 18., 22.]),
            ("unimog", [8., 9., 10., 12.]),
        ] {
            let p = &b.strassenantrieb[key];
            for (stage, cap) in b.fahrzeuge[key].tempo_m_pro_s.into_iter().enumerate() {
                let mut t = RoadTelemetry::restore(0.0, true, cap, p);
                let mut speed = 0.0;
                let mut sec = 0.0;
                let mut gears = vec![0];
                let mut time_99 = None;
                for _ in 0..(TICK_HZ * 150.) as usize {
                    let (next, _) = t.advance(speed, 1.0, false, true, cap, p, g, dt);
                    speed = next;
                    sec += dt;
                    if gears.last() != Some(&t.gear) {
                        gears.push(t.gear);
                    }
                    if speed >= cap * 0.99 && time_99.is_none() {
                        time_99 = Some(sec);
                    }
                    if speed >= cap * 0.999 && t.gear == 6 && !t.shifting() {
                        break;
                    }
                }
                assert!(
                    speed >= cap * 0.99,
                    "{key} stage {stage}: {speed}/{cap}, gears {gears:?}"
                );
                assert_eq!(t.gear, 6, "{key} stage {stage}: {gears:?}");
                assert_eq!(gears, vec![0, 1, 2, 3, 4, 5, 6]);
                let time = time_99.unwrap();
                let mut brake_distance = 0.0;
                loop {
                    let (next, d) = t.advance(speed, -1.0, false, true, cap, p, g, dt);
                    brake_distance += d;
                    speed = next;
                    if speed <= 0.0 {
                        break;
                    }
                    assert!(brake_distance < cap * cap / p.brems_m_pro_s2 + 1.0);
                }
                assert!(brake_distance > 0.0);
                let (old_time, old_brake) = legacy(old_caps[stage]);
                let (same_cap_time, same_cap_brake) = legacy(cap);
                let width = b.fahrzeuge[key].breite_m[stage];
                println!(
                    "{key} Stufe {stage}: alt {}/{} s/m; linear gleiches Tempo {same_cap_time:.2}s/{same_cap_brake:.2}m; jetzt {cap:.1}m/s, t99={time:.2}s, Bremse={brake_distance:.2}m, Gänge={gears:?}, Fläche alt {:.1} -> {:.1}m²/s",
                    old_time,
                    old_brake,
                    old_caps[stage] * width,
                    cap * width
                );
                // Nach dem Abbremsen Rückwärtsgang, nie gleichzeitig vorwärts.
                for _ in 0..300 {
                    let (next, _) = t.advance(speed, -1.0, false, true, cap, p, g, dt);
                    speed = next;
                }
                assert_eq!(t.gear, -1);
                assert!(speed < -0.5 && speed.abs() <= p.rueckwaerts_max_m_pro_s + 1e-8);
            }
        }
    }
    #[test]
    fn large_frame_is_same_as_fixed_ticks_and_migrated_speed_selects_gear() {
        let b = values();
        let p = &b.strassenantrieb["g_klasse"];
        let g = b.bewegung.schwerkraft_m_pro_s2;
        let cap = 18.0;
        let mut a = RoadTelemetry::restore(12.0, true, cap, p);
        assert!(a.gear >= 3, "migrated speed must not engage first gear");
        let mut c = a;
        let (mut s, d) = a.advance(12.0, 1.0, false, true, cap, p, g, 0.1);
        let mut dist = 0.0;
        let mut q = 12.0;
        for _ in 0..3 {
            let (n, d) = c.advance(q, 1., false, true, cap, p, g, 1.0 / TICK_HZ);
            q = n;
            dist += d;
        }
        assert!((s - q).abs() < 1e-7 && (d - dist).abs() < 1e-7);
        // Teilpedal nach vollem Zug: keine endlose Rück-/Hochschaltfolge.
        let initial = a.shift_seq;
        for _ in 0..900 {
            s = a.advance(s, 0.38, false, true, cap, p, g, 1.0 / TICK_HZ).0;
        }
        assert!(a.shift_seq.wrapping_sub(initial) <= 8);
    }
    #[test]
    fn helper_uses_target_speed_not_a_permanent_throttle() {
        let b = values();
        let p = &b.strassenantrieb["unimog"];
        let g = b.bewegung.schwerkraft_m_pro_s2;
        let cap = 13.0;
        let mut state = RoadTelemetry::restore(0.0, true, cap, p);
        let mut speed = 0.0;
        for _ in 0..1200 {
            speed = state
                .advance(speed, 0.5, true, true, cap, p, g, 1.0 / TICK_HZ)
                .0;
        }
        assert!((speed - cap * 0.5).abs() < 0.35, "helper speed {speed}");
    }
}
