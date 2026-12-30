//! E336 one calm round of a bird around its perch. Pure function of the
//! shared clock: it starts and ends exactly on the perch.
use super::{lifecycle::LifeId, places::Frame, score::ease};
use bevy::math::DVec3;
use std::f64::consts::TAU;

const ROUND_S: f64 = 11.;
const CROUCH_S: f64 = 0.28;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub frame: Frame,
    /// Seconds since the start, and until the feet touch the perch again.
    pub since_s: f64,
    pub left_s: f64,
    /// 0 beating wings, 1 gliding.
    pub glide: f32,
}
pub fn length_s() -> f64 {
    ROUND_S
}
fn at(home: &Frame, id: LifeId, s: f64) -> DVec3 {
    let k = ((s - CROUCH_S) / (ROUND_S - CROUCH_S)).clamp(0., 1.);
    // Soft start and stop, even pace in between.
    const E: f64 = 0.16;
    let way = |x: f64| if x < E { x * x / (2. * E) } else { x - E / 2. };
    let whole = 1. - E;
    let p = if k <= 0.5 { way(k) / whole } else { 1. - way(1. - k) / whole };
    let radius = 5. + 3. * id.unit(301);
    let side = if id.hash(302) % 2 == 0 { 1. } else { -1. };
    let (sin, cos) = (TAU * p).sin_cos();
    let high = (2.4 + 1.6 * id.unit(303)) * (std::f64::consts::PI * p).sin().powi(2) + 0.9 * (TAU / 2. * p).sin().max(0.).sqrt() * (p * (1. - p) * 4.);
    home.point(DVec3::new(side * radius * (1. - cos), high, -radius * 0.8 * sin))
}
/// `None` while it sits.
pub fn flight(home: &Frame, id: LifeId, t: f64) -> Option<Flight> {
    let cycle = 48. + 50. * id.unit(300);
    let (turn, s) = ((t / cycle).floor(), t.rem_euclid(cycle) - (cycle - ROUND_S));
    // Every other round is a quiet one.
    if s < 0. || id.hash(310 + (turn.rem_euclid(1e6)) as u64) % 2 == 0 {
        return None;
    }
    let here = at(home, id, s);
    let way = at(home, id, (s + 0.06).min(ROUND_S)) - at(home, id, (s - 0.06).max(0.));
    let perch = -home.back;
    let flat = way - home.up * way.dot(home.up);
    let flying = f64::from(ease((s / 0.9) as f32) * ease(((ROUND_S - s) / 1.1) as f32));
    // Turn the short way round instead of passing through a zero heading.
    let goal = flat.try_normalize().unwrap_or(perch);
    let angle = perch.cross(goal).dot(home.up).atan2(perch.dot(goal)) * flying;
    let look = perch * angle.cos() + home.up.cross(perch) * angle.sin();
    let frame = Frame::looking(here, home.up, look)?;
    let wave = (t * 0.9 + id.unit(304) * TAU).sin();
    let middle = ease(((s - 2.) / 1.) as f32) * ease(((ROUND_S - 2.2 - s) / 1.) as f32);
    Some(Flight { frame, since_s: s, left_s: ROUND_S - s, glide: ease(((wave - 0.1) / 0.5) as f32) * middle })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_round_is_closed_smooth_and_bird_like() {
        let home = Frame { origin: DVec3::Y * 1000., right: DVec3::X, up: DVec3::Y, back: DVec3::Z };
        let mut flown = 0;
        for slot in 0..12 {
            let id = LifeId { seed: 4, place: 2, slot };
            let mut last: Option<Flight> = None;
            for i in 0..60_000 {
                let t = f64::from(i) / 120.;
                let now = flight(&home, id, t);
                let (a, b) = (last.map_or(home, |f| f.frame), now.map_or(home, |f| f.frame));
                let step = a.origin.distance(b.origin) * 120.;
                assert!(step < 9.5, "{step} m/s at {t}");
                assert!(a.back.angle_between(b.back) < 0.09, "turns {} at {t}", a.back.angle_between(b.back));
                assert!(b.origin.y >= 999.999 && b.origin.y < 1006.);
                flown += usize::from(last.is_none() && now.is_some());
                last = now;
            }
        }
        assert!(flown > 12, "{flown}");
    }
}
