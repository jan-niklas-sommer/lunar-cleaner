//! Bahnplanung durch verbliebenes Eis eines Feldes und Lenkregler für Fahrzeuge.
//!
//! Gerechnet wird in den ebenen Feldkoordinaten von `PlanetGrid::to_local`. Eine
//! Bahn wird abgefahren und erst danach neu geplant. Jede Planung geht vom
//! tatsächlich verbliebenen Eis aus, damit am Ende auch verstreute Zellen drankommen.

use crate::{
    balancing::strata::{MaterialId, ToolFamily},
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::types::HexId,
};
use bevy::math::{DVec2, DVec3};
use std::collections::VecDeque;

/// Anteil der Breite, den benachbarte Bahnen auseinanderliegen.
const LANE_SHARE_EXACT: f64 = 0.92;
/// Fahrzeuge halten die Spur weniger genau.
const LANE_SHARE_VEHICLE: f64 = 0.85;
/// So viele Aufrufe liegen zwischen zwei Prüfungen, ob die Bahn noch lohnt.
const CHECK_INTERVAL: u32 = 15;

/// Gerades Stück in Bahnkoordinaten.
#[derive(Clone, Copy, Debug)]
struct Leg {
    from: DVec2,
    to: DVec2,
    work: bool,
    /// Freie Anfahrt: Ziel direkt ansteuern statt der Linie zu folgen
    approach: bool,
}

/// Nächste Wegpunkte (Einheitsvektoren). Host-intern, nicht repliziert.
#[derive(Clone, Debug)]
pub struct SweepRoute {
    pub hex: HexId,
    pub width_m: f64,
    /// Wendekreisradius; 0 = dreht auf der Stelle
    turn_m: f64,
    /// So weit liegt das Ziel auf der Bahn voraus
    lookahead_m: f64,
    legs: VecDeque<Leg>,
    /// Eisstellen der laufenden Bahn
    targets: Vec<DVec2>,
    /// Unterkante der ersten Bahn und Bahnabstand
    lanes: Option<(f64, f64)>,
    /// Bahnen quer statt längs
    turned: bool,
    last_lane: Option<f64>,
    thawed_at_plan: f64,
    calls: u32,
    rest_m: f64,
    finished_legs: u32,
    family: Option<ToolFamily>,
    detour: Option<DVec3>,
    retry_after: u32,
}

impl SweepRoute {
    pub fn new(hex: HexId, width_m: f64) -> Self {
        Self::for_vehicle(hex, width_m, 0.0, 2.0 * width_m.max(1.0))
    }

    /// Für Maschinen mit Wendekreis: mit Anlauf vor jeder Bahn und möglichst
    /// ohne enge Kehren.
    pub fn for_vehicle(hex: HexId, width_m: f64, turn_m: f64, lookahead_m: f64) -> Self {
        Self {
            hex,
            width_m: width_m.max(0.1),
            turn_m,
            lookahead_m,
            legs: VecDeque::new(),
            targets: Vec::new(),
            lanes: None,
            turned: false,
            last_lane: None,
            thawed_at_plan: -1.0,
            calls: 0,
            rest_m: f64::MAX,
            finished_legs: 0,
            family: None,
            detour: None,
            retry_after: 0,
        }
    }

    /// Nach einer Unterbrechung oder wenn ein Ziel unerreichbar scheint: neu
    /// und quer zur bisherigen Richtung planen.
    pub fn give_up(&mut self) {
        self.legs.clear();
        self.turned = !self.turned;
        self.lanes = None;
        self.last_lane = None;
        self.thawed_at_plan = -1.0;
        self.detour = None;
        self.retry_after = 0;
    }
    pub fn set_family(&mut self, family: ToolFamily) {
        self.family = Some(family);
    }
    pub fn set_detour(&mut self, aim: DVec3) {
        self.detour = Some(aim);
    }
    pub fn is_detouring(&self) -> bool {
        self.detour.is_some()
    }
    pub fn retry_later(&mut self) {
        self.give_up();
        self.retry_after = self.calls.saturating_add(CHECK_INTERVAL);
    }

    /// Weg bis zum Ende des laufenden Abschnitts.
    pub fn rest_m(&self) -> f64 {
        self.rest_m
    }

    /// Zählt abgeschlossene Abschnitte, für die Erkennung von Stillstand.
    pub fn finished_legs(&self) -> u32 {
        self.finished_legs
    }

    /// Nächstes Ziel ab `pos`; überspringt freie Bahnen und plant bei Bedarf neu.
    /// `true`, wenn auf dem Weg dorthin aufgetaut werden soll. `None` = Feld fertig.
    pub fn target(
        &mut self,
        grid: &PlanetGrid,
        ice: &IceWorld,
        pos: DVec3,
    ) -> Option<(DVec3, bool)> {
        if ice.is_complete(self.hex) {
            return None;
        }
        if ice.volume().is_some() {
            if let Some(aim) = self.detour {
                let distance = ground_distance(pos, aim, grid.radius());
                if distance > self.width_m.max(0.1) * 0.25 {
                    self.rest_m = distance;
                    return Some((aim, false));
                }
                // The old straight leg was the blocked route. Reusing it
                // after reversing around a trench can steer straight back
                // into the same obstruction. Re-plan the remaining work
                // from the recovered position, on the alternate lane axis.
                self.give_up();
            }
            // No reachable material is a waiting order, not an imaginary
            // finished field. Retry boundedly when a partner opens a path.
            if self.calls < self.retry_after {
                self.calls += 1;
                self.rest_m = 0.;
                return Some((pos.normalize(), false));
            }
        }
        let center = grid.center(self.hex);
        let far = ground_distance(center, pos, grid.radius());
        if far > hex_reach_m(grid, self.hex) + 4.0 * self.turn_m + 2.0 * self.width_m + 5.0 {
            self.rest_m = far;
            return Some((center, false));
        }

        let here = self.swap(grid.to_local(self.hex, pos));
        self.calls += 1;
        if self.calls.is_multiple_of(CHECK_INTERVAL) && self.lane_is_free(grid, ice, here) {
            self.legs.clear();
        }
        // Kurze Abschnitte können sofort erledigt sein.
        for _ in 0..16 {
            let Some(leg) = self.legs.front().copied() else {
                if !self.plan(grid, ice, here) {
                    if ice.volume().is_some() && !ice.is_complete(self.hex) {
                        self.retry_after = self.calls.saturating_add(CHECK_INTERVAL);
                        self.rest_m = 0.;
                        return Some((pos.normalize(), false));
                    }
                    return None;
                }
                continue;
            };
            let length = leg.from.distance(leg.to);
            let along = if length > 0.0 {
                (here - leg.from).dot(leg.to - leg.from) / length
            } else {
                length
            };
            let (aim, rest, done) = if leg.approach {
                let rest = here.distance(leg.to);
                (leg.to, rest, rest <= self.turn_m.max(0.02))
            } else {
                let t = ((along + self.lookahead_m) / length.max(1e-9)).clamp(0.0, 1.0);
                (
                    // Mit Wendekreis über das Ende hinaus zielen, sonst wird es dort hektisch.
                    if self.turn_m > 0.0 {
                        leg.from
                            + (leg.to - leg.from).normalize_or_zero() * (along + self.lookahead_m)
                    } else {
                        leg.from.lerp(leg.to, t)
                    },
                    length - along,
                    along >= length - 0.001,
                )
            };
            if done {
                self.legs.pop_front();
                self.finished_legs = self.finished_legs.wrapping_add(1);
                continue;
            }
            self.rest_m = rest;
            return Some((grid.from_local(self.hex, self.swap(aim)), leg.work));
        }
        Some((center, false))
    }

    /// Quer geplante Bahnen tauschen die Achsen. Ihre eigene Umkehrung.
    fn swap(&self, p: DVec2) -> DVec2 {
        if self.turned { DVec2::new(p.y, p.x) } else { p }
    }

    fn spacing(&self) -> f64 {
        (self.width_m * 0.7).clamp(0.5, 4.0)
    }

    /// Hat jemand anderes den Rest der Bahn schon freigelegt?
    fn lane_is_free(&self, grid: &PlanetGrid, ice: &IceWorld, here: DVec2) -> bool {
        let Some(last) = self.legs.back() else {
            return false;
        };
        // Kurz vor dem Ende auslaufen lassen, dort kann neben den Stellen noch Eis sein.
        let rest = here.distance(last.to);
        if rest < 4.0 * self.spacing() + 2.0 * self.turn_m {
            return false;
        }
        let approaching = self.legs.front().is_some_and(|leg| leg.approach);
        let direction = (last.to - last.from).normalize_or_zero();
        !self.targets.iter().any(|&p| {
            (approaching || (p - here).dot(direction) > 0.0)
                && ice.is_ice(grid, grid.from_local(self.hex, self.swap(p)))
        })
    }

    /// Sucht die nächste Bahn. `false`, wenn kein Eis mehr da ist.
    fn plan(&mut self, grid: &PlanetGrid, ice: &IceWorld, here: DVec2) -> bool {
        let thawed = if ice.volume().is_some() {
            ice.progress(self.hex)
        } else {
            ice.thawed_m2(self.hex)
        };
        let mut here = here;
        if thawed <= self.thawed_at_plan {
            // Die letzte Bahn hat nichts gebracht: von der anderen Seite versuchen.
            here = self.swap(here);
            self.give_up();
            here = self.swap(here);
        }
        self.thawed_at_plan = thawed;

        let spacing = self.spacing();
        let mut candidates = ice.remaining_ice(grid, self.hex, spacing);
        if let (Some(volume), Some(family)) = (ice.volume(), self.family) {
            // The default machines can work every material, so avoid costly
            // per-target sampling unless a frozen profile actually forbids one.
            if MaterialId::ALL
                .into_iter()
                .any(|id| volume.profile.material(id).efficiency(family) <= 0.0)
            {
                let baseline = volume.strata.baseline(grid, &volume.relief);
                candidates.retain(|&dir| {
                    volume
                        .excavation
                        .exposed_at(grid, &baseline, dir)
                        .ok()
                        .flatten()
                        .is_some_and(|id| volume.profile.material(id).efficiency(family) > 0.0)
                });
            }
        }
        let points: Vec<DVec2> = candidates
            .into_iter()
            .map(|dir| self.swap(grid.to_local(self.hex, dir)))
            .collect();
        if points.is_empty() {
            return false;
        }

        let (bottom, height) = *self.lanes.get_or_insert_with(|| {
            let share = if self.turn_m > 0.0 {
                LANE_SHARE_VEHICLE
            } else {
                LANE_SHARE_EXACT
            };
            // Neben einer gemeldeten Stelle kann bis zum Rand ihrer Kachel Eis sein.
            let low = points.iter().fold(f64::MAX, |a, p| a.min(p.y)) - spacing * 0.5;
            let high = points.iter().fold(f64::MIN, |a, p| a.max(p.y)) + spacing * 0.5;
            let count = ((high - low) / (self.width_m * share)).ceil().max(1.0);
            (low, (high - low) / count)
        });
        let lane_of = |p: &DVec2| ((p.y - bottom) / height).floor() as i64;
        let lane_y = |lane: i64| bottom + (lane as f64 + 0.5) * height;

        let mut lanes: Vec<i64> = points.iter().map(lane_of).collect();
        lanes.sort_unstable();
        lanes.dedup();
        let lane = match self.last_lane {
            // Am Rand anfangen, damit nichts zwischen fertigen Bahnen übrig bleibt.
            None => {
                let (first, last) = (lanes[0], lanes[lanes.len() - 1]);
                if (lane_y(first) - here.y).abs() <= (lane_y(last) - here.y).abs() {
                    first
                } else {
                    last
                }
            }
            Some(y) => {
                let cost = |lane: i64| {
                    let step = (lane_y(lane) - y).abs();
                    let easy = 2.0 * self.turn_m;
                    if step >= easy {
                        step
                    } else {
                        easy + 2.0 * (easy - step)
                    }
                };
                lanes
                    .into_iter()
                    .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
                    .unwrap()
            }
        };
        let y = lane_y(lane);
        self.last_lane = Some(y);

        self.targets = points.into_iter().filter(|p| lane_of(p) == lane).collect();
        self.targets.sort_by(|a, b| a.x.total_cmp(&b.x));
        // Zusammenhängende Stücke; dazwischen bleibt der Brenner aus.
        let mut parts: Vec<(f64, f64)> = Vec::new();
        for p in &self.targets {
            let (from, to) = (p.x - spacing, p.x + spacing);
            match parts.last_mut() {
                Some(part) if from <= part.1 + spacing => part.1 = to,
                _ => parts.push((from, to)),
            }
        }
        if (parts[parts.len() - 1].1 - here.x).abs() < (parts[0].0 - here.x).abs() {
            parts.reverse();
            for part in &mut parts {
                *part = (part.1, part.0);
            }
        }

        let at = |x: f64| DVec2::new(x, y);
        let direction = (parts[0].1 - parts[0].0).signum();
        let run_in = parts[0].0 - direction * 1.5 * self.turn_m;
        let leg = |from: f64, to: f64, work| Leg {
            from: at(from),
            to: at(to),
            work,
            approach: false,
        };
        self.legs.clear();
        self.legs.push_back(Leg {
            from: here,
            to: at(run_in),
            work: false,
            approach: true,
        });
        let mut x = run_in;
        for (from, to) in parts {
            if from != x {
                self.legs.push_back(leg(x, from, false));
            }
            self.legs.push_back(leg(from, to, true));
            x = to;
        }
        true
    }
}

/// Bogenlänge am Boden.
pub fn ground_distance(a: DVec3, b: DVec3, radius_m: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius_m
}

/// Umkreisradius eines Feldes am Boden.
pub fn hex_reach_m(grid: &PlanetGrid, hex: HexId) -> f64 {
    let center = grid.center(hex);
    grid.corners(hex)
        .iter()
        .map(|&corner| ground_distance(center, corner, grid.radius()))
        .fold(0.0, f64::max)
}

/// Lenkt eine Maschine mit Wendekreis zu einem Punkt.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pilot {
    reversing: bool,
}

impl Pilot {
    /// Liefert Gas und Lenkung. `rest_m` = Weg bis zur nächsten Kurve oder zum Halt.
    pub fn steer(
        &mut self,
        pos: DVec3,
        forward: DVec3,
        max_speed: f64,
        turn_m: f64,
        radius_m: f64,
        aim: DVec3,
        rest_m: f64,
    ) -> (f32, f32) {
        let up = pos.normalize();
        let flat = aim - up * aim.dot(up);
        // Genau gegenüber gibt es keine Richtung: geradeaus ist so gut wie jede andere.
        let Some(wanted) = flat.try_normalize() else {
            return (1.0, 0.0);
        };
        let distance = ground_distance(pos, aim, radius_m);
        let right = forward.cross(up);
        let (x, y) = (wanted.dot(right), wanted.dot(forward));
        let angle = x.atan2(y);

        // Liegt das Ziel im Wendekreis, würde die Maschine es ewig umrunden.
        let side = distance * x.abs() - turn_m;
        let miss = (side * side + (distance * y).powi(2)).sqrt();
        self.reversing = distance < 3.0 * turn_m
            && angle.abs() > 0.3
            && miss < turn_m * if self.reversing { 1.25 } else { 0.95 };
        if self.reversing {
            return (-0.6, 0.0);
        }
        let curve = (1.0 - (angle.abs() - 0.15) / 0.9).clamp(0.35, 1.0);
        let brake = (rest_m / max_speed.max(0.1)).clamp(0.35, 1.0);
        (
            curve.min(brake) as f32,
            (angle * 2.0).clamp(-1.0, 1.0) as f32,
        )
    }
}
