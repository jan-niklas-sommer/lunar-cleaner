//! E331-E337 what somebody does next. A closed, deterministic sequence of
//! authored clips with soft transitions: a pure function of identity and
//! time. Nobody rolls dice per frame and no two neighbours move in step.
use super::lifecycle::LifeId;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub name: &'static str,
    pub seconds: f32,
    pub looped: bool,
    /// Ground covered per loop; zero for everything on the spot.
    pub stride_m: f32,
    /// All skinned vertices and held props over the whole clip.
    /// `[min x, min y, min z, max x, max y, max z]`
    pub hull: [f32; 6],
    /// Authored moment, e.g. the axe hitting the block.
    pub event_s: Option<f32>,
}

/// `(clip, clip time, weight)`; the weights add up to one.
pub type Mix = [(usize, f32, f32); 2];

#[derive(Clone, Debug, PartialEq)]
struct Beat {
    start: f32,
    seconds: f32,
    clip: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    beats: Vec<Beat>,
    seconds: f32,
    fade_s: f32,
}

pub fn ease(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn clip_time(clip: &Clip, t: f32) -> f32 {
    if clip.looped {
        t.rem_euclid(clip.seconds)
    } else {
        t.clamp(0., clip.seconds)
    }
}

impl Score {
    /// Lines of `(clip, repeats)`. The same clip twice in a row simply goes on.
    pub fn new(clips: &[Clip], lines: &[(usize, u32)], fade_s: f32) -> Option<Self> {
        let timed: Vec<(usize, f32)> = lines
            .iter()
            .map(|&(clip, times)| Some((clip, clips.get(clip)?.seconds * times.max(1) as f32)))
            .collect::<Option<_>>()?;
        Self::timed(clips, &timed, fade_s)
    }
    /// Lines of `(clip, seconds)`: loops may stop anywhere, the fade hides it.
    pub fn timed(clips: &[Clip], lines: &[(usize, f32)], fade_s: f32) -> Option<Self> {
        let mut beats: Vec<Beat> = Vec::new();
        let mut clock = 0.;
        for &(clip, seconds) in lines {
            let c = clips.get(clip)?;
            // A single action can not be looped by accident.
            let seconds = if c.looped { seconds } else { c.seconds };
            if !(seconds.is_finite() && seconds > 0.) {
                return None;
            }
            match beats.last_mut() {
                Some(b) if b.clip == clip && c.looped => b.seconds += seconds,
                _ => beats.push(Beat { start: clock, seconds, clip }),
            }
            clock += seconds;
        }
        let shortest = beats.iter().map(|b| b.seconds).fold(f32::INFINITY, f32::min);
        (!beats.is_empty()).then(|| Self { beats, seconds: clock, fade_s: fade_s.min(shortest * 0.45) })
    }

    /// Shuffled day of `rounds` pieces out of an authored repertoire.
    /// A piece is a phrase whose first and last pose fit the resting pose.
    pub fn from_pieces(
        clips: &[Clip],
        pieces: &[(&[(usize, u32)], u32)],
        rounds: usize,
        id: LifeId,
        fade_s: f32,
    ) -> Option<Self> {
        let total: u32 = pieces.iter().map(|p| p.1).sum();
        if total == 0 {
            return None;
        }
        let (mut lines, mut last) = (Vec::new(), usize::MAX);
        for round in 0..rounds {
            let mut pick = 0;
            for retry in 0..4 {
                let mut n = (id.hash(900 + (round * 4 + retry) as u64) % u64::from(total)) as u32;
                pick = pieces.iter().position(|p| {
                    let hit = n < p.1;
                    n = n.saturating_sub(p.1);
                    hit
                })?;
                if pick != last || pieces.len() == 1 {
                    break;
                }
            }
            last = pick;
            lines.extend_from_slice(pieces[pick].0);
        }
        Self::new(clips, &lines, fade_s)
    }

    pub fn seconds(&self) -> f32 {
        self.seconds
    }
    pub fn clips(&self) -> impl Iterator<Item = usize> + '_ {
        self.beats.iter().map(|b| b.clip)
    }

    pub fn at(&self, clips: &[Clip], t: f64) -> Mix {
        let t = t.rem_euclid(f64::from(self.seconds)) as f32;
        let i = self.beats.partition_point(|b| b.start <= t).saturating_sub(1);
        let beat = &self.beats[i];
        let into = t - beat.start;
        let last = &self.beats[(i + self.beats.len() - 1) % self.beats.len()];
        let w = if self.beats.len() == 1 { 1. } else { ease(into / self.fade_s) };
        [
            (beat.clip, clip_time(&clips[beat.clip], into), w),
            // The old movement keeps going while it fades: no freeze frame.
            (last.clip, clip_time(&clips[last.clip], last.seconds + into), 1. - w),
        ]
    }

    /// Running clip, time since it began (repeats included) and the one before.
    pub fn beat(&self, t: f64) -> (usize, f32, usize) {
        let t = t.rem_euclid(f64::from(self.seconds)) as f32;
        let i = self.beats.partition_point(|b| b.start <= t).saturating_sub(1);
        let last = &self.beats[(i + self.beats.len() - 1) % self.beats.len()];
        (self.beats[i].clip, t - self.beats[i].start, last.clip)
    }

    /// Did an authored moment pass between two readings of the same clock?
    pub fn struck(&self, clips: &[Clip], from: f64, to: f64) -> Option<usize> {
        if !(to > from && to - from < 0.5) {
            return None;
        }
        let read = |t: f64| self.at(clips, t)[0];
        let (a, b) = (read(from), read(to));
        let at = clips[b.0].event_s?;
        let crossed = if a.0 == b.0 && a.1 <= b.1 { a.1 < at && at <= b.1 } else { at <= b.1 };
        (crossed && b.2 > 0.5).then_some(b.0)
    }
}

/// A small group shares one conversation: exactly one person speaks, the
/// others listen, sometimes everybody laughs.
pub fn conversation(
    clips: &[Clip],
    heads: usize,
    id: LifeId,
    speak: &[usize],
    listen: &[usize],
    laugh: Option<usize>,
) -> Option<Vec<Score>> {
    if heads == 0 {
        return None;
    }
    let mut lines = vec![Vec::new(); heads];
    let mut before = usize::MAX;
    for turn in 0..12_u64 {
        let mut speaker = (id.hash(300 + turn) % heads as u64) as usize;
        if speaker == before && heads > 1 {
            speaker = (speaker + 1) % heads;
        }
        before = speaker;
        let repeats = 1 + (id.hash(330 + turn) % 2) as u32;
        let said = speak[(id.hash(360 + turn) % speak.len() as u64) as usize];
        let length = clips.get(said)?.seconds * repeats as f32;
        for (head, line) in lines.iter_mut().enumerate() {
            if head == speaker {
                line.push((said, length));
            } else {
                let hears = listen[(id.hash(400 + turn * 7 + head as u64) % listen.len() as u64) as usize];
                line.push((hears, length));
            }
            if let Some(laugh) = laugh.filter(|_| turn % 4 == 3) {
                line.push((laugh, clips.get(laugh)?.seconds));
            }
        }
    }
    let scores: Vec<_> = lines.iter().map(|l| Score::timed(clips, l, 0.6)).collect::<Option<_>>()?;
    // Unequal clip lengths would slowly let the talk drift apart.
    scores
        .iter()
        .all(|s| (s.seconds - scores[0].seconds).abs() < 0.02)
        .then_some(scores)
}

/// Walking is driven by covered ground, not by time: feet never slide.
pub fn stride(clip: &Clip, way_m: f64) -> f32 {
    if clip.stride_m <= 0. {
        return 0.;
    }
    ((way_m / f64::from(clip.stride_m)).rem_euclid(1.) as f32 * clip.seconds).min(clip.seconds)
}

/// Eased weight towards a wanted clip, for behaviour that is not scheduled.
#[derive(Clone, Debug, PartialEq)]
pub struct Blend(Vec<f32>);
impl Blend {
    pub fn new(clips: usize, first: usize) -> Self {
        Self((0..clips).map(|i| if i == first { 1. } else { 0. }).collect())
    }
    pub fn toward(&mut self, clip: usize, dt: f32, seconds: f32) {
        let step = (dt / seconds.max(0.01)).clamp(0., 1.);
        for (i, w) in self.0.iter_mut().enumerate() {
            let goal = if i == clip { 1. } else { 0. };
            *w += (goal - *w).clamp(-step, step);
        }
        let sum: f32 = self.0.iter().sum();
        self.0.iter_mut().for_each(|w| *w /= sum.max(1e-6));
    }
    pub fn weights(&self) -> &[f32] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const fn clip(name: &'static str, seconds: f32, looped: bool, event_s: Option<f32>) -> Clip {
        Clip { name, seconds, looped, stride_m: 0., hull: [0.; 6], event_s }
    }
    const CLIPS: &[Clip] = &[
        clip("Stehen", 6., true, None),
        clip("Reden", 6., true, None),
        clip("Zuhoeren", 6., true, None),
        clip("Lachen", 3., true, None),
        clip("Hacken", 2.6, true, Some(1.3)),
        clip("HolzGreifen", 4., false, None),
    ];
    fn id(slot: u16) -> LifeId {
        LifeId { seed: 9, place: 4, slot }
    }
    fn weights(m: Mix) -> [f32; 6] {
        let mut w = [0.; 6];
        m.iter().for_each(|c| w[c.0] += c.2);
        w
    }
    #[test]
    fn no_weight_and_no_pose_ever_jumps() {
        for slot in 0..12 {
            let s = Score::from_pieces(CLIPS, &[(&[(4, 5)], 3), (&[(0, 1)], 2), (&[(5, 1), (4, 3)], 2)], 9, id(slot), 0.5).unwrap();
            let mut old = s.at(CLIPS, -1. / 60.);
            for i in 0..=(s.seconds() * 60.) as usize + 2 {
                let new = s.at(CLIPS, i as f64 / 60.);
                let (a, b) = (weights(old), weights(new));
                assert!((b.iter().sum::<f32>() - 1.).abs() < 1e-5);
                assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.08), "{slot} {i}");
                for c in new.iter().filter(|c| c.2 > 0.) {
                    assert!((0. ..=CLIPS[c.0].seconds).contains(&c.1));
                    if let Some(o) = old.iter().find(|o| o.0 == c.0 && o.2 > 0.02) {
                        let l = CLIPS[c.0].seconds;
                        let d = (c.1 - o.1).rem_euclid(l);
                        assert!(d < 0.02 || l - d < 0.02, "{slot} {i} {d}");
                    }
                }
                old = new;
            }
        }
    }
    #[test]
    fn neighbours_do_not_share_a_rhythm() {
        let make = |slot| Score::from_pieces(CLIPS, &[(&[(0, 1)], 2), (&[(4, 4)], 2), (&[(5, 1)], 1)], 8, id(slot), 0.5).unwrap();
        let different = (1..12).filter(|s| make(*s) != make(0)).count();
        assert!(different >= 10);
        assert_eq!(make(3), make(3));
    }
    #[test]
    fn one_speaks_and_the_group_stays_together() {
        for slot in 0..20 {
            for heads in 2..=3 {
                let s = conversation(CLIPS, heads, id(slot), &[1], &[2, 0], Some(3)).unwrap();
                for t in 0..(s[0].seconds() as usize) {
                    let now: Vec<_> = s.iter().map(|s| s.at(CLIPS, t as f64 + 0.9)[0].0).collect();
                    let speaking = now.iter().filter(|c| **c == 1).count();
                    let laughing = now.iter().filter(|c| **c == 3).count();
                    assert!(speaking == 1 && laughing == 0 || laughing == heads, "{now:?}");
                }
            }
        }
    }
    #[test]
    fn every_blow_is_heard_once() {
        let s = Score::new(CLIPS, &[(4, 5), (0, 1)], 0.4).unwrap();
        let mut hits = 0;
        for i in 0..(s.seconds() * 60.) as usize {
            hits += usize::from(s.struck(CLIPS, i as f64 / 60., (i + 1) as f64 / 60.).is_some());
        }
        assert_eq!(hits, 5);
        assert!(s.struck(CLIPS, 0., 30.).is_none());
    }
    #[test]
    fn a_blend_reaches_its_goal_smoothly() {
        let mut b = Blend::new(3, 0);
        for _ in 0..60 {
            let old = b.clone();
            b.toward(2, 1. / 60., 0.4);
            assert!(b.weights().iter().zip(old.weights()).all(|(a, b)| (a - b).abs() < 0.09));
            assert!((b.weights().iter().sum::<f32>() - 1.).abs() < 1e-5);
        }
        assert!(b.weights()[2] > 0.999);
    }
    #[test]
    fn steps_follow_the_ground() {
        let mut walk = clip("Gehen", 1., true, None);
        walk.stride_m = 0.8;
        assert!((stride(&walk, 0.4) - 0.5).abs() < 1e-6);
        assert!((stride(&walk, 1_000.4) - 0.5).abs() < 1e-3);
    }
}
