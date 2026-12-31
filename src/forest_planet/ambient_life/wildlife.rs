//! E338 shy foxes, hares and roe deer. Pure behaviour in body space: calm,
//! alert, visible flight towards cover, calm again if there is none. This
//! file never removes an animal. That is the life cycle's decision and needs
//! full cover from every player.
use super::{lifecycle::LifeId, settings::Shyness};
use bevy::math::DVec3;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Species {
    Fox,
    Hare,
    Deer,
}
impl Species {
    /// Body radius for trunks, rocks and walls.
    pub fn girth_m(self) -> f64 {
        match self {
            Self::Fox => 0.26,
            Self::Hare => 0.17,
            Self::Deer => 0.42,
        }
    }
}

/// Real ground and real obstacles of the running world.
pub trait Ground {
    /// Dry, walkable, thawed earth below this direction.
    fn stand(&self, direction: DVec3) -> Option<DVec3>;
    /// Nothing solid within `girth` on the straight way.
    fn free(&self, from: DVec3, to: DVec3, girth: f64) -> bool;
}
/// Something upright and opaque: trunk, rock, house.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub at: DVec3,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mood {
    Calm,
    Alert { left_s: f64 },
    Flee { run_m: f64 },
    /// Out of breath, no cover found: slows down in plain sight.
    Settle { left_s: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Animal {
    pub id: LifeId,
    pub species: Species,
    pub foot: DVec3,
    /// Unit tangent, direction of view.
    pub heading: DVec3,
    pub mood: Mood,
    pub speed: f64,
    /// Total way, drives the leg phase so that no paw slides.
    pub way_m: f64,
    /// Has really run from a player since it came home.
    pub fled: bool,
    pub calm_s: f64,
}

/// All observers contribute to the survey footprint, regardless of iteration
/// order. A stationary first player must not starve a moving second player.
/// Missing or newly added observers also invalidate the previous footprint.
pub fn needs_resurvey(previous: &[DVec3], current: &[DVec3], threshold_m: f64) -> bool {
    let unmatched = |a: &[DVec3], b: &[DVec3]| {
        a.iter().any(|p| !b.iter().any(|q| p.distance(*q) <= threshold_m))
    };
    unmatched(previous, current) || unmatched(current, previous)
}

const RISE_S: f64 = 0.45;
const SETTLE_S: f64 = 1.1;

fn tangent(v: DVec3, up: DVec3) -> Option<DVec3> {
    (v - up * v.dot(up)).try_normalize()
}
fn turned(heading: DVec3, up: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    heading * c + up.cross(heading) * s
}
fn signed(from: DVec3, to: DVec3, up: DVec3) -> f64 {
    up.dot(from.cross(to)).atan2(from.dot(to))
}

impl Animal {
    pub fn new(id: LifeId, species: Species, foot: DVec3, heading: DVec3) -> Option<Self> {
        let heading = tangent(heading, foot.try_normalize()?)?;
        Some(Self {
            id, species, foot, heading,
            mood: Mood::Calm, speed: 0., way_m: 0., fled: false,
            calm_s: id.unit(11) * 20.,
        })
    }

    pub fn tick(&mut self, dt: f64, shy: &Shyness, players: &[DVec3], covers: &[Cover], ground: &impl Ground) {
        if !(dt > 0. && dt <= 0.25) || !self.foot.is_finite() {
            return;
        }
        let nearest = players
            .iter()
            .filter(|p| p.is_finite())
            .map(|p| p.distance(self.foot))
            .fold(f64::INFINITY, f64::min);
        self.mood = match self.mood {
            Mood::Calm if nearest < shy.flucht_m => Mood::Alert { left_s: shy.schreck_s * 0.35 },
            Mood::Calm if nearest < shy.aufmerken_m => Mood::Alert { left_s: shy.schreck_s },
            Mood::Alert { left_s } if left_s > dt => Mood::Alert { left_s: left_s - dt },
            Mood::Alert { .. } if nearest < shy.flucht_m => Mood::Flee { run_m: 0. },
            // Watches the player, does not run from someone far away.
            Mood::Alert { .. } if nearest < shy.aufmerken_m => Mood::Alert { left_s: 0. },
            Mood::Alert { .. } => Mood::Calm,
            Mood::Flee { run_m } if run_m >= shy.ausdauer_m => Mood::Settle { left_s: SETTLE_S },
            Mood::Settle { left_s } if left_s > dt => Mood::Settle { left_s: left_s - dt },
            Mood::Settle { .. } => Mood::Alert { left_s: shy.schreck_s },
            mood => mood,
        };
        self.calm_s = if self.mood == Mood::Calm { self.calm_s + dt } else { self.calm_s };
        let wish = match self.mood {
            Mood::Flee { .. } => shy.tempo_m_pro_s,
            _ => 0.,
        };
        let step = shy.tempo_m_pro_s / if wish > self.speed { RISE_S } else { SETTLE_S } * dt;
        self.speed += (wish - self.speed).clamp(-step, step);
        let up = self.foot.normalize();
        let limit = shy.wendung_grad_pro_s.to_radians() * dt;
        if let Mood::Alert { .. } = self.mood {
            // Head and body turn towards the player before it runs.
            if let Some(p) = players.iter().min_by(|a, b| a.distance(self.foot).total_cmp(&b.distance(self.foot))) {
                if let Some(look) = tangent(*p - self.foot, up) {
                    let off = signed(self.heading, look, up);
                    let turn = (off.abs() - 0.6).max(0.) * off.signum();
                    self.heading = turned(self.heading, up, turn.clamp(-limit * 0.5, limit * 0.5));
                }
            }
        }
        if self.speed <= 1e-4 {
            return;
        }
        if let Mood::Flee { .. } = self.mood {
            if let Some(goal) = self.choose(up, players, covers, ground) {
                let off = signed(self.heading, goal, up);
                self.heading = turned(self.heading, up, off.clamp(-limit, limit));
            }
        }
        // Turn on the spot first, then gather speed.
        let way = self.speed * dt;
        let ahead = |heading: DVec3| {
            let to = ground.stand((self.foot + heading * way).normalize())?;
            let climb = (to.length() - self.foot.length()).abs();
            (climb <= way * 0.9 + 0.02 && ground.free(self.foot, to, self.species.girth_m())).then_some(to)
        };
        match ahead(self.heading) {
            Some(to) => {
                let went = to.distance(self.foot);
                self.foot = to;
                self.way_m += went;
                if let Mood::Flee { run_m } = &mut self.mood {
                    *run_m += went;
                    self.fled = true;
                }
                let up = self.foot.normalize();
                self.heading = tangent(self.heading, up).unwrap_or(self.heading);
            }
            None => {
                // Never through a trunk, a wall or into the lake.
                self.speed = (self.speed - 3. * step).max(0.);
                if let Mood::Flee { run_m } = &mut self.mood {
                    *run_m += way;
                }
            }
        }
    }

    /// Best of a fan of directions: away from everybody, free ground ahead,
    /// and towards the lee side of something solid.
    fn choose(&self, up: DVec3, players: &[DVec3], covers: &[Cover], ground: &impl Ground) -> Option<DVec3> {
        let away = players
            .iter()
            .filter(|p| p.is_finite())
            .filter_map(|p| {
                let d = self.foot - *p;
                Some(tangent(d, up)? / d.length().max(1.))
            })
            .sum::<DVec3>();
        let away = tangent(away, up).unwrap_or(self.heading);
        let lee = covers
            .iter()
            .filter_map(|c| {
                let threat = players.iter().min_by(|a, b| a.distance(c.at).total_cmp(&b.distance(c.at)))?;
                let behind = c.at + tangent(c.at - *threat, up)? * (c.radius + 1.2);
                let to = behind - self.foot;
                let d = to.length();
                let dir = tangent(to, up)?;
                (d < 30. && dir.dot(away) > 0.1).then_some((dir, c.radius / (4. + d)))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        choose_direction(self, up, away, lee.map(|(l, _)| l), ground)
    }
}

/// Upper-bound ordering is exact: each candidate has at most four successful
/// walkability probes. Evaluate the best possible score first, and skip only
/// candidates that cannot match the best confirmed score (including tie order).
/// Thus the expensive terrain/frost/obstacle queries scale with contenders,
/// not always 17 * 4. No temporal reuse: the same current ground and cover
/// are considered on every frame, and the final footstep is still validated.
fn choose_direction(animal: &Animal, up: DVec3, away: DVec3, lee: Option<DVec3>, ground: &impl Ground) -> Option<DVec3> {
    #[derive(Clone, Copy)]
    struct Candidate {
        index: usize,
        dir: DVec3,
        escape: f64,
        shelter: f64,
        bend: f64,
    }
    impl Candidate {
        fn score(self, open: f64) -> f64 {
            // Same evaluation order and exact score as the exhaustive fan.
            2.2 * open + self.escape + 0.7 * self.shelter - 0.35 * self.bend
        }
        fn key(self, open: f64) -> (f64, usize) { (self.score(open), self.index) }
    }
    let compare = |a: (f64, usize), b: (f64, usize)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
    let mut candidates: [Candidate; 17] = std::array::from_fn(|i| {
        // 0, +1, -1, +2, ... and equal scores prefer the last original index.
        let i32 = i as i32;
        let k = if i32 % 2 == 1 { (i32 + 1) / 2 } else { -(i32 / 2) };
        let dir = turned(away, up, f64::from(k) * TAU / 24.);
        Candidate { index: i, dir, escape: dir.dot(away), shelter: lee.map_or(0., |l| l.dot(dir).max(0.)), bend: signed(animal.heading, dir, up).abs() / PI }
    });
    candidates.sort_unstable_by(|a, b| compare(b.key(1.), a.key(1.)));
    let mut best: Option<(Candidate, f64)> = None;
    for c in candidates {
        let upper = c.key(1.);
        if best.is_some_and(|(b, open)| upper.0.is_finite() && b.score(open).is_finite()
            && compare(upper, b.key(open)).is_lt()) {
            // We cannot improve on best even if every next step were clear.
            continue;
        }
        let mut open = 0.;
        let mut from = animal.foot;
        for n in 1..=4 {
            let to = ground.stand((animal.foot + c.dir * (n as f64 * 1.1)).normalize());
            let Some(to) = to.filter(|to| ground.free(from, *to, animal.species.girth_m() + 0.08)) else { break };
            open += 0.25;
            from = to;
        }
        if open > 0. && best.is_none_or(|(b, previous)| compare(c.key(open), b.key(previous)).is_gt()) {
            best = Some((c, open));
        }
    }
    best.map(|(c, _)| c.dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Exhaustive reference to the pre-optimization fan. Compare exact direction,
    /// including the original last-index tie break, with mixed blocked/open paths.
    fn exhaustive(a: &Animal, up: DVec3, away: DVec3, lee: Option<DVec3>, ground: &impl Ground) -> Option<DVec3> {
        (0..17).filter_map(|i| {
            let k = if i % 2 == 1 { (i + 1) / 2 } else { -(i / 2) };
            let dir = turned(away, up, f64::from(k) * TAU / 24.);
            let mut open = 0.;
            let mut from = a.foot;
            for n in 1..=4 {
                let to = ground.stand((a.foot + dir * (n as f64 * 1.1)).normalize());
                let Some(to) = to.filter(|to| ground.free(from, *to, a.species.girth_m() + 0.08)) else { break };
                open += 0.25;
                from = to;
            }
            let bent = signed(a.heading, dir, up).abs() / PI;
            let shelter = lee.map_or(0., |l| l.dot(dir).max(0.));
            (open > 0.).then_some((dir, 2.2 * open + dir.dot(away) + 0.7 * shelter - 0.35 * bent))
        }).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(dir, _)| dir)
    }
    struct Counted<'a> {
        inner: &'a Meadow,
        stand_calls: std::cell::Cell<usize>,
        free_calls: std::cell::Cell<usize>,
    }
    impl<'a> Counted<'a> {
        fn new(inner: &'a Meadow) -> Self {
            Self { inner, stand_calls: 0.into(), free_calls: 0.into() }
        }
    }
    impl Ground for Counted<'_> {
        fn stand(&self, d: DVec3) -> Option<DVec3> {
            self.stand_calls.set(self.stand_calls.get() + 1);
            self.inner.stand(d)
        }
        fn free(&self, from: DVec3, to: DVec3, girth: f64) -> bool {
            self.free_calls.set(self.free_calls.get() + 1);
            self.inner.free(from, to, girth)
        }
    }
    #[test]
    fn open_fan_needs_four_instead_of_sixty_eight_ground_queries() {
        let a = animal(Species::Fox);
        let m = Meadow::default();
        let reference = Counted::new(&m);
        let optimized = Counted::new(&m);
        let args = (DVec3::Y, DVec3::X, None);
        assert_eq!(choose_direction(&a, args.0, args.1, args.2, &optimized),
            exhaustive(&a, args.0, args.1, args.2, &reference));
        assert_eq!((reference.stand_calls.get(), reference.free_calls.get()), (68, 68));
        assert_eq!((optimized.stand_calls.get(), optimized.free_calls.get()), (4, 4));
    }
    #[test]
    fn pruned_fan_matches_exhaustive_with_mixed_obstacles_and_ties() {
        for species in [Species::Fox, Species::Hare, Species::Deer] {
            for i in 0..48 {
                let a = animal(species);
                let mut m = Meadow { lake: Some((at(3., -2.), 1.1)), ..Default::default() };
                for j in 0..12 {
                    let (s, c) = (f64::from(i * 19 + j * 17) * 0.75).sin_cos();
                    let dist = 1.4 + f64::from(j) * 0.23;
                    m.trunks.push(Cover { at: at(s * dist, c * dist), radius: 0.2 + f64::from(j % 3) * 0.2 });
                }
                let away = turned(DVec3::X, DVec3::Y, f64::from(i) * TAU / 48.);
                let lee = (i % 2 == 0).then_some(turned(away, DVec3::Y, 1.1));
                let reference = Counted::new(&m);
                let optimized = Counted::new(&m);
                assert_eq!(choose_direction(&a, DVec3::Y, away, lee, &optimized),
                    exhaustive(&a, DVec3::Y, away, lee, &reference));
                assert!(optimized.stand_calls.get() <= reference.stand_calls.get());
                assert!(optimized.free_calls.get() <= reference.free_calls.get());
            }
        }
    }
    #[test]
    fn habitat_survey_follows_every_observer_without_order_churn() {
        let a = DVec3::new(0., 1000., 0.);
        let b = DVec3::new(70., 998., 0.);
        let previous = [a, b];
        assert!(!needs_resurvey(&previous, &[b, a], 12.));
        assert!(!needs_resurvey(&previous, &[a, b + DVec3::X], 12.));
        assert!(needs_resurvey(&previous, &[a, b + DVec3::X * 13.], 12.));
        assert!(needs_resurvey(&previous, &[a], 12.));
        assert!(needs_resurvey(&[a], &previous, 12.));
        assert!(needs_resurvey(&previous, &[], 12.));
        assert!(!needs_resurvey(&[], &[], 12.));
    }
    const R: f64 = 1000.;
    const SHY: Shyness = Shyness {
        aufmerken_m: 14., flucht_m: 9., schreck_s: 0.6, tempo_m_pro_s: 6., wendung_grad_pro_s: 260., ausdauer_m: 45.,
    };
    #[derive(Default)]
    struct Meadow {
        trunks: Vec<Cover>,
        lake: Option<(DVec3, f64)>,
    }
    fn at(x: f64, z: f64) -> DVec3 {
        DVec3::new(x, R, z).normalize() * R
    }
    impl Ground for Meadow {
        fn stand(&self, d: DVec3) -> Option<DVec3> {
            let p = d * R;
            self.lake.is_none_or(|(c, r)| c.distance(p) > r).then_some(p)
        }
        fn free(&self, a: DVec3, b: DVec3, girth: f64) -> bool {
            self.trunks.iter().all(|t| {
                let d = b - a;
                let k = ((t.at - a).dot(d) / d.length_squared().max(1e-9)).clamp(0., 1.);
                (a + d * k).distance(t.at) >= t.radius + girth
            })
        }
    }
    fn animal(species: Species) -> Animal {
        Animal::new(LifeId { seed: 1, place: 2, slot: 0 }, species, at(0., 0.), DVec3::X).unwrap()
    }
    fn run(a: &mut Animal, seconds: f64, players: &[DVec3], m: &Meadow, mut each: impl FnMut(&Animal, DVec3, DVec3)) {
        for _ in 0..(seconds * 60.) as usize {
            let (foot, heading) = (a.foot, a.heading);
            a.tick(1. / 60., &SHY, players, &m.trunks, m);
            each(a, foot, heading);
        }
    }
    #[test]
    fn a_distant_player_does_not_scare_it() {
        let mut a = animal(Species::Deer);
        run(&mut a, 20., &[at(0., 40.)], &Meadow::default(), |a, _, _| assert_eq!(a.mood, Mood::Calm));
        assert_eq!(a.foot, at(0., 0.));
    }
    #[test]
    fn it_watches_before_it_runs_and_runs_away() {
        let mut a = animal(Species::Fox);
        let p = [at(0., 8.)];
        let mut watched = 0;
        run(&mut a, 3., &p, &Meadow::default(), |a, _, _| {
            if matches!(a.mood, Mood::Alert { .. }) { watched += 1; assert!(!a.fled); }
        });
        assert!(watched >= 10);
        assert!(a.fled && a.foot.distance(p[0]) > 15.);
    }
    #[test]
    fn no_teleport_and_no_snapping_turn() {
        for species in [Species::Fox, Species::Hare, Species::Deer] {
            let mut a = animal(species);
            let limit = SHY.wendung_grad_pro_s.to_radians() / 60. + 0.01;
            run(&mut a, 20., &[at(3., 5.)], &Meadow::default(), |a, foot, heading| {
                assert!(a.foot.distance(foot) <= SHY.tempo_m_pro_s / 60. + 1e-6);
                assert!(a.heading.angle_between(heading) <= limit);
                assert!((a.heading.length() - 1.).abs() < 1e-9 && a.heading.dot(a.foot.normalize()).abs() < 1e-6);
            });
        }
    }
    #[test]
    fn trunks_and_lakes_are_never_crossed() {
        let mut m = Meadow { lake: Some((at(0., -22.), 9.)), ..Default::default() };
        for i in 0..40 {
            let (s, c) = (i as f64 * 2.4).sin_cos();
            let r = 3. + i as f64 * 0.7;
            m.trunks.push(Cover { at: at(s * r, c * r), radius: 0.35 });
        }
        for species in [Species::Fox, Species::Hare, Species::Deer] {
            let mut a = animal(species);
            run(&mut a, 25., &[at(0., 6.)], &m, |a, _, _| {
                assert!(m.trunks.iter().all(|t| t.at.distance(a.foot) >= t.radius + species.girth_m() - 1e-6));
                assert!(m.stand(a.foot.normalize()).is_some());
            });
            assert!(a.foot.distance(at(0., 0.)) > 6., "{species:?} is stuck");
        }
    }
    #[test]
    fn it_heads_for_the_lee_side_of_a_rock() {
        let rock = Cover { at: at(4., -10.), radius: 1.4 };
        let m = Meadow { trunks: vec![rock], ..Default::default() };
        let mut a = animal(Species::Hare);
        let p = at(0., 6.);
        let mut hidden = false;
        run(&mut a, 6., &[p], &m, |a, _, _| {
            let (d, t) = (a.foot - p, rock.at - p);
            let k = t.dot(d) / d.length_squared();
            hidden |= k > 0. && k < 1. && (p + d * k).distance(rock.at) < rock.radius - 0.3;
        });
        assert!(hidden);
    }
    #[test]
    fn without_cover_it_calms_down_in_sight_and_can_be_scared_again() {
        let mut a = animal(Species::Deer);
        let m = Meadow::default();
        run(&mut a, 20., &[at(0., 6.)], &m, |_, _, _| {});
        assert_eq!(a.mood, Mood::Calm);
        assert!(a.speed < 1e-3 && a.fled);
        let rest = a.foot;
        let close = [a.foot + a.heading * 5.];
        run(&mut a, 4., &close, &m, |_, _, _| {});
        assert!(a.foot.distance(rest) > 8.);
    }
    #[test]
    fn the_same_input_gives_the_same_flight() {
        let go = || { let mut a = animal(Species::Fox); run(&mut a, 8., &[at(2., 5.)], &Meadow::default(), |_, _, _| {}); a };
        assert_eq!(go(), go());
    }
}
