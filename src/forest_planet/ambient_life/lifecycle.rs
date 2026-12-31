//! E330 one shared life cycle for residents, pets, birds and wildlife.
//! Pure state, no ECS, no clock of its own, never saved and without any
//! influence on progress, heat or money.
use std::collections::BTreeMap;

/// World, place and role. Identical on every machine, across rebase, LOD and
/// rejoin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LifeId {
    pub seed: u64,
    pub place: u64,
    pub slot: u16,
}
impl LifeId {
    pub fn hash(self, salt: u64) -> u64 {
        let mut x = self.seed
            ^ self.place.rotate_left(21)
            ^ (u64::from(self.slot) << 48)
            ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }
    /// 0..1
    pub fn unit(self, salt: u64) -> f64 {
        (self.hash(salt) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// Uninterrupted unseen time before anybody comes home.
    pub arrive_hidden_s: f64,
    /// Uninterrupted full cover before a fled animal is gone.
    pub flee_covered_s: f64,
    pub flee_cooldown_s: f64,
    /// A longer frame proves nothing about the time in between.
    pub longest_frame_s: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Ground, roof or shore still frozen.
    Ineligible,
    /// Thawed, models are loading.
    Queued,
    /// Everything loaded, waiting for an unseen moment.
    Ready { hidden_s: f64 },
    Present { hidden_s: f64 },
    /// Fled wildlife stays away for a while.
    Away { left_s: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leave {
    #[default]
    Stay,
    /// The scenery around it is being unloaded.
    Streaming,
    /// Has really run from a player.
    Fled,
}

/// What the world says about one place in this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    pub thawed: bool,
    pub resident: bool,
    pub loaded: bool,
    pub leave: Leave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Load,
    /// Show it in this very frame.
    Admit,
    /// Remove it in this very frame.
    Retire,
    /// Drop a hidden, never shown preload.
    Unload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// Beside every picture or behind something solid.
    Unseen,
    /// Behind something solid for every player.
    Covered,
}

#[derive(Default)]
pub struct Lifecycle {
    phases: BTreeMap<LifeId, Phase>,
    /// Leave reason is part of the continuous visibility proof. In particular,
    /// a fled animal keeps the stricter Covered question until retirement,
    /// even if its old habitat is no longer streamed.
    retiring: BTreeMap<LifeId, Leave>,
    /// Round robin start for the expensive sight question.
    next: Option<LifeId>,
    /// Per-frame queue, capacity reused across ticks instead of allocating and
    /// stable-sorting a fresh vector of candidates every frame.
    waiting: Vec<LifeId>,
}

impl Lifecycle {
    pub fn phase(&self, id: LifeId) -> Phase {
        self.phases.get(&id).copied().unwrap_or(Phase::Ineligible)
    }
    pub fn present(&self) -> impl Iterator<Item = LifeId> + '_ {
        self.phases.iter().filter(|(_, p)| matches!(p, Phase::Present { .. })).map(|(id, _)| *id)
    }
    /// Another world or session. The caller removes the models.
    pub fn clear(&mut self) {
        self.phases.clear();
        self.retiring.clear();
        self.next = None;
        self.waiting.clear();
    }
    pub fn len(&self) -> usize {
        self.phases.len()
    }
    pub fn is_empty(&self) -> bool {
        self.phases.is_empty()
    }

    /// `ask` is called at most `budget` times and answers for the pose of
    /// this very frame, so the last check and the change can never drift
    /// apart. A place without an answer in this frame keeps no credit.
    pub fn tick(
        &mut self,
        readings: &BTreeMap<LifeId, Reading>,
        dt: f64,
        timing: Timing,
        capacity: usize,
        budget: usize,
        mut ask: impl FnMut(LifeId, Question) -> bool,
    ) -> Vec<(LifeId, Step)> {
        let mut out = Vec::new();
        let dt = if dt.is_finite() && dt > 0. { dt } else { 0. };
        let proven = dt > 0. && dt <= timing.longest_frame_s;
        // A place that left the list entirely was unloaded with its scenery.
        let gone: Vec<_> = self.phases.keys().filter(|id| !readings.contains_key(*id)).copied().collect();
        for id in gone {
            match self.phases[&id] {
                // Never drop a visible one here: ask below as Streaming.
                Phase::Present { .. } => {}
                Phase::Away { left_s } if left_s > dt => {
                    self.phases.insert(id, Phase::Away { left_s: left_s - dt });
                }
                old => {
                    self.phases.remove(&id);
                    if matches!(old, Phase::Queued | Phase::Ready { .. }) {
                        out.push((id, Step::Unload));
                    }
                }
            }
        }
        for (&id, r) in readings {
            let old = self.phase(id);
            let new = match old {
                Phase::Ineligible if r.thawed && r.resident => {
                    out.push((id, Step::Load));
                    Phase::Queued
                }
                Phase::Queued | Phase::Ready { .. } if !r.thawed || !r.resident => {
                    out.push((id, Step::Unload));
                    Phase::Ineligible
                }
                Phase::Queued if r.loaded => Phase::Ready { hidden_s: 0. },
                Phase::Ready { .. } if !r.loaded => Phase::Queued,
                Phase::Away { left_s } if left_s > dt => Phase::Away { left_s: left_s - dt },
                Phase::Away { .. } => Phase::Ineligible,
                p => p,
            };
            if new != Phase::Ineligible || self.phases.contains_key(&id) {
                self.phases.insert(id, new);
            }
        }
        let mut present = self.present().count();
        // A visibility proof cannot cross a Stay interval or a change of
        // question. Streaming uses Unseen, but an animal that really fled
        // must never fall back to that weaker test.
        self.retiring.retain(|id, _| matches!(self.phases.get(id), Some(Phase::Present { .. })));
        for (&id, phase) in &mut self.phases {
            if let Phase::Present { hidden_s } = phase {
                let prior = self.retiring.get(&id).copied().unwrap_or(Leave::Stay);
                let current = readings.get(&id).map_or(Leave::Streaming, |r| r.leave);
                let current = if prior == Leave::Fled { Leave::Fled } else { current };
                if current != prior || current == Leave::Stay {
                    *hidden_s = 0.;
                }
                if current == Leave::Stay {
                    self.retiring.remove(&id);
                } else {
                    self.retiring.insert(id, current);
                }
            }
        }
        let retiring = &self.retiring;
        let leave = |id: &LifeId| retiring.get(id).copied().unwrap_or(Leave::Stay);
        let mut waiting = std::mem::take(&mut self.waiting);
        waiting_order(&self.phases, self.next, &self.retiring, &mut waiting);
        for (n, id) in waiting.iter().copied().enumerate() {
            let phase = self.phases[&id];
            if n >= budget {
                self.phases.insert(id, match phase {
                    Phase::Ready { .. } => Phase::Ready { hidden_s: 0. },
                    _ => Phase::Present { hidden_s: 0. },
                });
                continue;
            }
            self.next = Some(LifeId { slot: id.slot.wrapping_add(1), ..id });
            match phase {
                Phase::Ready { hidden_s } => {
                    if present >= capacity || !proven || !ask(id, Question::Unseen) {
                        self.phases.insert(id, Phase::Ready { hidden_s: 0. });
                    } else if hidden_s + dt >= timing.arrive_hidden_s {
                        present += 1;
                        self.phases.insert(id, Phase::Present { hidden_s: 0. });
                        out.push((id, Step::Admit));
                    } else {
                        self.phases.insert(id, Phase::Ready { hidden_s: hidden_s + dt });
                    }
                }
                Phase::Present { hidden_s } => {
                    let fled = leave(&id) == Leave::Fled;
                    let (question, needed) = if fled {
                        (Question::Covered, timing.flee_covered_s)
                    } else {
                        (Question::Unseen, timing.arrive_hidden_s)
                    };
                    if !proven || !ask(id, question) {
                        self.phases.insert(id, Phase::Present { hidden_s: 0. });
                    } else if hidden_s + dt >= needed {
                        present -= 1;
                        self.phases.insert(id, if fled {
                            Phase::Away { left_s: timing.flee_cooldown_s }
                        } else {
                            Phase::Ineligible
                        });
                        out.push((id, Step::Retire));
                    } else {
                        self.phases.insert(id, Phase::Present { hidden_s: hidden_s + dt });
                    }
                }
                _ => {}
            }
        }
        self.waiting = waiting;
        self.phases.retain(|_, p| *p != Phase::Ineligible);
        self.retiring.retain(|id, _| matches!(self.phases.get(id), Some(Phase::Present { .. })));
        out
    }
}

/// Two ordered passes replace the old stable priority sort. A BTreeMap is
/// already sorted by LifeId; each pass walks the exact rotated key order,
/// first credited candidates and then uncredited ones. Work O(P log P) in the
/// worst case because retirement membership is a map lookup, but no comparison
/// sort (and therefore no repeated phase lookup in the comparator), nor any
/// new queue allocation once capacity reaches the observed high-water mark.
fn waiting_order(phases: &BTreeMap<LifeId, Phase>, next: Option<LifeId>, retiring: &BTreeMap<LifeId, Leave>, out: &mut Vec<LifeId>) {
    out.clear();
    let start = next.unwrap_or(LifeId { seed: 0, place: 0, slot: 0 });
    for credit in [true, false] {
        for (&id, phase) in phases.range(start..).chain(phases.range(..start)) {
            let hidden_s = match phase {
                Phase::Ready { hidden_s } => *hidden_s,
                Phase::Present { hidden_s } if retiring.contains_key(&id) => *hidden_s,
                _ => continue,
            };
            if (hidden_s > 0.) == credit {
                out.push(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: Timing = Timing { arrive_hidden_s: 0.6, flee_covered_s: 0.25, flee_cooldown_s: 5., longest_frame_s: 0.1 };
    const DT: f64 = 1. / 60.;
    fn id(slot: u16) -> LifeId {
        LifeId { seed: 7, place: 3, slot }
    }
    fn home() -> Reading {
        Reading { thawed: true, resident: true, loaded: true, leave: Leave::Stay }
    }
    fn run(l: &mut Lifecycle, r: Reading, seconds: f64, seen: bool) -> Vec<Step> {
        let all = BTreeMap::from([(id(0), r)]);
        (0..(seconds / DT).round() as usize)
            .flat_map(|_| l.tick(&all, DT, T, 8, 4, |_, _| !seen))
            .map(|(_, s)| s)
            .collect()
    }
    #[test]
    fn reused_queue_matches_original_stable_sort_and_rotated_ties() {
        let phases: BTreeMap<_, _> = (0..100u16).map(|i| (id(i), match i % 4 {
            0 => Phase::Queued,
            1 => Phase::Ready { hidden_s: if i % 3 == 0 { 0.3 } else { 0. } },
            2 => Phase::Present { hidden_s: if i % 5 == 0 { 0.2 } else { 0. } },
            _ => Phase::Away { left_s: 2. },
        })).collect();
        let retiring: BTreeMap<_, _> = (0..100u16).filter(|i| i % 4 == 2 && i % 3 != 0).map(|i| (id(i), Leave::Fled)).collect();
        let mut actual = Vec::new();
        for start in [None, Some(id(0)), Some(id(14)), Some(id(49)), Some(id(100))] {
            let mut reference: Vec<_> = phases.iter().filter(|(i, p)| match p {
                Phase::Ready { .. } => true,
                Phase::Present { .. } => retiring.contains_key(i),
                _ => false,
            }).map(|(i, _)| *i).collect();
            let offset = start.map_or(0, |n| reference.partition_point(|i| *i < n));
            reference.rotate_left(offset);
            reference.sort_by_key(|i| !matches!(phases[i], Phase::Ready { hidden_s } | Phase::Present { hidden_s } if hidden_s > 0.));
            waiting_order(&phases, start, &retiring, &mut actual);
            assert_eq!(actual, reference);
        }
    }
    #[test]
    fn frozen_places_stay_empty_even_unseen() {
        let mut l = Lifecycle::default();
        assert!(run(&mut l, Reading { thawed: false, ..home() }, 5., false).is_empty());
        assert!(l.is_empty());
    }
    #[test]
    fn staring_keeps_the_village_empty_and_a_glance_away_brings_it_back() {
        let mut l = Lifecycle::default();
        assert_eq!(run(&mut l, home(), 20., true), [Step::Load]);
        assert!(run(&mut l, home(), 0.5, false).is_empty());
        assert!(run(&mut l, home(), 0.02, true).is_empty());
        assert!(run(&mut l, home(), 0.5, false).is_empty(), "credit survived a look");
        assert_eq!(run(&mut l, home(), 0.3, false), [Step::Admit]);
    }
    #[test]
    fn nobody_appears_before_the_model_is_there() {
        let mut l = Lifecycle::default();
        assert_eq!(run(&mut l, Reading { loaded: false, ..home() }, 5., false), [Step::Load]);
        assert_eq!(l.phase(id(0)), Phase::Queued);
        assert_eq!(run(&mut l, home(), 1., false), [Step::Admit]);
    }
    #[test]
    fn a_long_frame_proves_nothing() {
        let mut l = Lifecycle::default();
        let all = BTreeMap::from([(id(0), home())]);
        for _ in 0..20 {
            for (_, s) in l.tick(&all, 0.7, T, 8, 4, |_, _| true) {
                assert_eq!(s, Step::Load);
            }
        }
    }
    #[test]
    fn villagers_never_leave_in_sight_and_never_flee() {
        let mut l = Lifecycle::default();
        run(&mut l, home(), 1., false);
        assert!(run(&mut l, home(), 30., false).is_empty());
        let out = Reading { leave: Leave::Streaming, ..home() };
        assert!(run(&mut l, out, 30., true).is_empty());
        assert_eq!(run(&mut l, Reading { resident: false, ..out }, 0.7, false), [Step::Retire]);
    }
    #[test]
    fn a_place_dropped_from_the_list_still_waits_for_an_unseen_moment() {
        let mut l = Lifecycle::default();
        run(&mut l, home(), 1., false);
        let none = BTreeMap::new();
        for _ in 0..600 {
            assert!(l.tick(&none, DT, T, 8, 4, |_, _| false).is_empty());
        }
        let steps: Vec<_> = (0..60).flat_map(|_| l.tick(&none, DT, T, 8, 4, |_, _| true)).collect();
        assert_eq!(steps, [(id(0), Step::Retire)]);
        assert!(l.is_empty());
    }
    #[test]
    fn fled_animals_need_cover_and_come_back_only_after_the_cooldown() {
        let mut l = Lifecycle::default();
        run(&mut l, home(), 1., false);
        let fled = Reading { leave: Leave::Fled, ..home() };
        let all = BTreeMap::from([(id(0), fled)]);
        for _ in 0..300 {
            // Unseen (looked away) but not covered.
            assert!(l.tick(&all, DT, T, 8, 4, |_, q| q == Question::Unseen).is_empty());
        }
        assert_eq!(run(&mut l, fled, 0.3, false), [Step::Retire]);
        assert!(run(&mut l, home(), 4.5, false).is_empty());
        assert_eq!(run(&mut l, home(), 2., false), [Step::Load, Step::Admit]);
    }
    #[test]
    fn fleeing_keeps_strict_cover_even_after_habitat_is_streamed_out() {
        let mut l = Lifecycle::default();
        assert_eq!(run(&mut l, home(), 1., false), [Step::Load, Step::Admit]);
        let fled = Reading { leave: Leave::Fled, ..home() };
        assert!(run(&mut l, fled, 0.1, true).is_empty());
        let none = BTreeMap::new();
        // Looking away never qualifies, even without the original habitat.
        for _ in 0..300 {
            assert!(l.tick(&none, DT, T, 8, 4, |_, q| q == Question::Unseen).is_empty());
        }
        assert!(matches!(l.phase(id(0)), Phase::Present { .. }));
        let steps: Vec<_> = (0..20)
            .flat_map(|_| l.tick(&none, DT, T, 8, 4, |_, q| q == Question::Covered))
            .collect();
        assert_eq!(steps, [(id(0), Step::Retire)]);
        assert!(matches!(l.phase(id(0)), Phase::Away { .. }));
    }
    #[test]
    fn retirement_credit_cannot_cross_a_stay_or_stricter_cover_question() {
        let mut l = Lifecycle::default();
        run(&mut l, home(), 1., false);
        let streaming = Reading { leave: Leave::Streaming, ..home() };
        assert!(run(&mut l, streaming, 0.5, false).is_empty());
        assert!(run(&mut l, home(), 0.1, false).is_empty());
        assert!(run(&mut l, streaming, 0.15, false).is_empty());
        assert!(run(&mut l, streaming, 0.3, false).is_empty());
        let fled = Reading { leave: Leave::Fled, ..home() };
        assert!(run(&mut l, fled, 0.1, false).is_empty());
        assert_eq!(run(&mut l, fled, 0.2, false), [Step::Retire]);
    }
    #[test]
    fn budget_and_capacity_hold_and_everyone_gets_a_turn() {
        let mut l = Lifecycle::default();
        let all: BTreeMap<_, _> = (0..12).map(|i| (id(i), home())).collect();
        let mut admitted = std::collections::BTreeSet::new();
        for _ in 0..3000 {
            let mut asked = 0;
            for (id, s) in l.tick(&all, DT, T, 9, 2, |_, _| { asked += 1; true }) {
                if s == Step::Admit { assert!(admitted.insert(id)); }
            }
            assert!(asked <= 2);
        }
        assert_eq!(admitted.len(), 9);
        assert_eq!(l.present().count(), 9);
    }
    #[test]
    fn a_stubbornly_visible_place_does_not_block_the_others() {
        let mut l = Lifecycle::default();
        let all: BTreeMap<_, _> = (0..6).map(|i| (id(i), home())).collect();
        for _ in 0..2000 {
            l.tick(&all, DT, T, 9, 1, |i, _| i.slot >= 3);
        }
        assert_eq!(l.present().map(|i| i.slot).collect::<Vec<_>>(), [3, 4, 5]);
    }
    #[test]
    fn ids_are_stable_and_spread() {
        assert_eq!(id(4).hash(1), id(4).hash(1));
        assert_ne!(id(4).hash(1), id(5).hash(1));
        assert!((0..500).all(|i| (0. ..1.).contains(&id(i).unit(9))));
    }
}
