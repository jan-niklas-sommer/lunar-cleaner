//! Optional, local walking suggestions. Pass a shortlist of current, confirmed
//! surface directions in priority order, never camera positions or mesh IDs.
//! A point on a roof/tree is only a bearing. The caller must supply a real
//! ground approach if it wants to include such a target in a walk.
//!
//! The only walker here is a temporary copy of E247's movement controller.
//! No input is dispatched to the session. Suggestions expire with their
//! source pose, support/obstacle publication or target selection.
use crate::{
    global_movement::{GlobalMovement, MovementInput, MovementSettings},
    preview_world_support::WorldSupport,
    terrain::ForestTerrain,
};
use bevy::math::DVec3;

/// Work bounds, independent of world radius and frost resolution. One request
/// shares one step allowance across successful legs and rejected alternatives.
pub const MAX_TARGETS: usize = 12;
pub const MAX_LEGS: usize = 4;
pub const MAX_STEPS: usize = 1536;
const MAX_BUILDINGS: usize = 16;
const MAX_DETOURS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    /// Index in the original input, including skipped or duplicate candidates.
    pub target: usize,
    /// Walked reference-sphere arc length of this leg, including a bend.
    pub distance_m: f64,
    /// Draw both segments through this actual road/entrance direction.
    /// Drawing a chord directly to the target would cross a rejected segment.
    pub via: Option<DVec3>,
    /// One or more external collision reads on the way here were unavailable.
    /// Draw an explicitly tentative suggestion, never a guaranteed clear path.
    pub uncertain: bool,
}

/// Dry terrain and resident support only. No claim about trees, traffic or
/// other scene obstacles outside WorldSupport. Every returned leg is tentative.
pub fn plan(
    terrain: &ForestTerrain,
    support: &WorldSupport,
    settings: &MovementSettings,
    start: DVec3,
    targets: &[DVec3],
) -> Vec<Leg> {
    plan_with_obstacles(terrain, support, settings, start, targets, |_, _, _| None)
}

/// On demand only. The optional native sweep receives body-space foot
/// positions (from, to) and standing height, all in metres. Some(true)
/// rejects the candidate; Some(false) requires complete current coverage
/// including support residency. None permits a *tentative* dry-land hint.
/// The caller checks that the confirmed standing foot matches the starting
/// support before offering a fully checked route. This is not a heat ray.
///
/// Greedy nearest viable stop. If all direct legs fail, try a bounded number
/// of bends on existing E244 building approaches. A rejected or unfinished
/// segment is never appended, nor can its endpoint become the next origin.
pub fn plan_with_obstacles(
    terrain: &ForestTerrain,
    support: &WorldSupport,
    settings: &MovementSettings,
    start: DVec3,
    targets: &[DVec3],
    blocked: impl FnMut(DVec3, DVec3, f64) -> Option<bool>,
) -> Vec<Leg> {
    plan_bounded(terrain, support, settings, start, targets, MAX_STEPS, blocked)
}

/// Stricter on-demand variant for expensive exact scene sweeps. Unknown
/// coverage rejects a leg (never downgraded into guessed HD walkability).
/// The caller can reduce the shared budget; it cannot exceed MAX_STEPS.
pub fn plan_strict_with_budget(
    terrain: &ForestTerrain,
    support: &WorldSupport,
    settings: &MovementSettings,
    start: DVec3,
    targets: &[DVec3],
    step_budget: usize,
    mut blocked: impl FnMut(DVec3, DVec3, f64) -> Option<bool>,
) -> Vec<Leg> {
    plan_bounded(terrain, support, settings, start, targets, step_budget.min(MAX_STEPS),
        |from, to, height| Some(blocked(from, to, height).unwrap_or(true)))
}

fn plan_bounded(
    terrain: &ForestTerrain,
    support: &WorldSupport,
    settings: &MovementSettings,
    start: DVec3,
    targets: &[DVec3],
    step_budget: usize,
    blocked: impl FnMut(DVec3, DVec3, f64) -> Option<bool>,
) -> Vec<Leg> {
    if step_budget == 0 || settings.validate().is_err() || !unit(start) || targets.is_empty() {
        return Vec::new();
    }
    // Restrict advice to the existing dry walking branch, even for a player
    // who also owns swimming, jump or flight capabilities.
    let dry = MovementSettings {
        swim: None,
        ..*settings
    };
    let start = start.normalize();
    let Ok(mut walker) = GlobalMovement::new(
        terrain,
        support,
        start,
        start.any_orthonormal_vector(),
        0.,
        &dry,
    ) else {
        return Vec::new();
    };
    let mut remaining = Vec::with_capacity(MAX_TARGETS);
    for (index, &dir) in targets.iter().take(MAX_TARGETS).enumerate() {
        if unit(dir)
            && distinct(start, dir)
            && remaining.iter().all(|&(_, other)| distinct(other, dir))
        {
            remaining.push((index, dir.normalize()));
        }
    }
    let mut probe = Probe {
        terrain,
        support,
        dry,
        blocked,
        steps: step_budget,
    };
    let mut legs = Vec::with_capacity(MAX_LEGS);
    let mut tentative = false;
    while legs.len() < MAX_LEGS && !remaining.is_empty() && probe.steps > 0 {
        let origin = walker.direction();
        let mut direct = Vec::with_capacity(remaining.len());
        for &(target, to) in &remaining {
            direct.push(Leg {
                target,
                distance_m: arc(origin, to, terrain.radius_m()),
                via: None,
                uncertain: tentative,
            });
        }
        direct.sort_by(order);
        let mut accepted = direct
            .into_iter()
            .find_map(|leg| probe.attempt(walker, leg, targets));
        if accepted.is_none() && probe.steps > 0 {
            let bends = approaches(terrain, support, origin, &remaining, tentative);
            accepted = bends
                .into_iter()
                .find_map(|leg| probe.attempt(walker, leg, targets));
        }
        let Some((next, leg)) = accepted else {
            break;
        };
        walker = next;
        tentative = leg.uncertain;
        remaining.retain(|&(index, _)| index != leg.target);
        legs.push(leg);
    }
    legs
}

fn unit(v: DVec3) -> bool {
    v.is_finite() && v.is_normalized()
}

/// Only coincident or antipodal directions lack a unique short bearing.
/// This numerical tolerance is many orders below a single fine frost cell.
fn distinct(a: DVec3, b: DVec3) -> bool {
    a.cross(b).length() > 64. * f64::EPSILON
}

fn arc(a: DVec3, b: DVec3, radius: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius
}

fn order(a: &Leg, b: &Leg) -> std::cmp::Ordering {
    a.distance_m
        .total_cmp(&b.distance_m)
        .then(a.target.cmp(&b.target))
}

fn approaches(
    terrain: &ForestTerrain,
    support: &WorldSupport,
    origin: DVec3,
    remaining: &[(usize, DVec3)],
    uncertain: bool,
) -> Vec<Leg> {
    let mut best = Vec::with_capacity(MAX_DETOURS + 1);
    for building in support.buildings().take(MAX_BUILDINGS) {
        // Existing route order: road, approach, outer stair, step, inside.
        // Each candidate is only a suggestion until both actual sweeps pass.
        let path = &building.route;
        for &via in path
            .first()
            .into_iter()
            .chain(path.iter().rev().skip(1).take(2))
        {
            if !unit(via) || !distinct(origin, via) {
                continue;
            }
            let first = arc(origin, via, terrain.radius_m());
            for &(target, to) in remaining {
                if !distinct(via, to) {
                    continue;
                }
                let leg = Leg {
                    target,
                    distance_m: first + arc(via, to, terrain.radius_m()),
                    via: Some(via),
                    uncertain,
                };
                let at = best.partition_point(|other| !order(other, &leg).is_gt());
                if at < MAX_DETOURS {
                    best.insert(at, leg);
                    best.truncate(MAX_DETOURS);
                }
            }
        }
    }
    best
}

struct Probe<'a, F> {
    terrain: &'a ForestTerrain,
    support: &'a WorldSupport,
    dry: MovementSettings,
    blocked: F,
    steps: usize,
}

impl<F: FnMut(DVec3, DVec3, f64) -> Option<bool>> Probe<'_, F> {
    fn attempt(
        &mut self,
        mut walker: GlobalMovement,
        mut leg: Leg,
        targets: &[DVec3],
    ) -> Option<(GlobalMovement, Leg)> {
        if let Some(via) = leg.via {
            self.walk(&mut walker, via, &mut leg.uncertain)?;
        }
        self.walk(
            &mut walker,
            targets[leg.target].normalize(),
            &mut leg.uncertain,
        )?;
        Some((walker, leg))
    }

    fn walk(&mut self, walker: &mut GlobalMovement, to: DVec3, tentative: &mut bool) -> Option<()> {
        let from = walker.direction();
        if !distinct(from, to) {
            return None;
        }
        let heading = (to - from * to.dot(from)).try_normalize()?;
        let yaw = heading
            .dot(walker.heading().cross(from))
            .atan2(heading.dot(walker.heading()));
        let s = &self.dry;
        let time = arc(from, to, self.terrain.radius_m()) / s.walk_speed_m_s;
        // Keep each dry advance within *one* E247 substep, including its
        // vertical bound. A hostile profile cannot spend unbounded work on
        // one proposal. Arc length is never truncated to fit this budget.
        let cap = s.max_dt_s.min(s.max_substep_s);
        let bound = s
            .walk_speed_m_s
            .max(s.jump_speed_m_s + s.gravity_m_s2 * cap);
        let dt_max = cap.min(s.max_substep_distance_m / bound).next_down();
        let count = (time / dt_max).ceil();
        if !(1. ..=self.steps as f64).contains(&count) {
            return None;
        }
        let dt = time / count;
        let mut last_clear = None;
        for step in 0..count as usize {
            self.steps -= 1;
            let input = MovementInput {
                forward: 1.,
                yaw_rad: if step == 0 { yaw } else { 0. },
                ..Default::default()
            };
            let mut denied = false;
            let read = walker
                .step_with_sweep(self.terrain, self.support, s, input, dt, |a, b, height| {
                    // A standing recheck at the previous exact swept endpoint
                    // is redundant for this one immutable scene publication.
                    if denied || (a == b && last_clear == Some(b)) {
                        return denied;
                    }
                    match (self.blocked)(a, b, height) {
                        Some(true) => denied = true,
                        Some(false) => last_clear = Some(b),
                        None => *tentative = true,
                    }
                    denied
                })
                .ok()?;
            if denied || read.substeps != 1 || read.blocked || !walker.grounded() || read.landed {
                return None;
            }
        }
        // Check the actual integrated destination, never accept a partially
        // traversed section due to clamped dt, a height change or round-off.
        (walker.direction().distance(to) <= 64. * f64::EPSILON * count).then_some(())
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
