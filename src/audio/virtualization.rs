//! Logical clock for live but inaudible machines. No PCM/decoder/entity in
//! this map: only a source key, current clip, fractional seconds and pitch.
//! Real sink playback is not sample-clock-observable in headless mode; the
//! continuous logical timeline estimates it from the actual applied speed.
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Importance {
    #[default]
    Ordinary,
    Partner,
    Own,
}
#[derive(Clone, Debug)]
struct Clock {
    path: String,
    seconds: f64,
    rate: f32,
    last: f64,
    seen: u64,
}
#[derive(Default)]
pub struct VirtualVoices {
    clocks: BTreeMap<String, Clock>,
    frame: u64,
    pub epoch: Option<u64>,
}
impl VirtualVoices {
    pub fn reset(&mut self, epoch: Option<u64>) {
        self.clocks.clear();
        self.epoch = epoch;
    }
    pub fn begin(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }
    pub fn observe(
        &mut self,
        key: &str,
        path: &str,
        now: f64,
        target: f32,
        drivetrain: bool,
    ) -> (f64, f32) {
        let c = self.clocks.entry(key.to_owned()).or_insert_with(|| Clock {
            path: path.into(),
            seconds: 0.,
            rate: target,
            last: now,
            seen: self.frame,
        });
        if c.path != path || now < c.last {
            *c = Clock {
                path: path.into(),
                seconds: 0.,
                rate: target,
                last: now,
                seen: self.frame,
            };
        }
        let dt = (now - c.last).max(0.);
        // Pitch applied at the preceding tick remains valid until the next
        // mixer update, including a long render stall or virtual interval.
        c.seconds += dt * f64::from(c.rate);
        let speed = if drivetrain { 34. } else { 11. };
        c.rate += (target - c.rate) * (1. - (-(dt.min(0.1) as f32) * speed).exp());
        c.last = now;
        c.seen = self.frame;
        (c.seconds, c.rate)
    }
    pub fn forget(&mut self, key: &str) {
        self.clocks.remove(key);
    }
    pub fn finish(&mut self) {
        self.clocks.retain(|_, c| c.seen == self.frame);
    }
    pub fn len(&self) -> usize {
        self.clocks.len()
    }
    #[cfg(test)]
    pub fn contains(&self, key: &str) -> bool {
        self.clocks.contains_key(key)
    }
}
pub fn resume_frame(seconds: f64, sample_rate: u32, frames: usize) -> u32 {
    if frames == 0 || !seconds.is_finite() || seconds <= 0. {
        return 0;
    }
    ((seconds * f64::from(sample_rate))
        .rem_euclid(frames as f64)
        .floor()) as u32
}
/// Soft roll-off at the physical listening horizon. Spatial positioning and
/// bus budget remain in the existing mixer, not a second inverse-square gain.
pub fn horizon(distance: f64, max: f64) -> f32 {
    if !distance.is_finite() || max <= 0. {
        return 0.;
    }
    let t = ((distance / max - 0.8) / 0.2).clamp(0., 1.) as f32;
    1. - t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_keeps_fractional_phase_and_reclaims_sources() {
        let mut v = VirtualVoices::default();
        for n in 0..=999 {
            v.begin();
            let (s, r) = v.observe("a", "loop", n as f64 / 60., 1.25, false);
            assert!((s - n as f64 / 60. * 1.25).abs() < 1e-10);
            assert_eq!(r, 1.25);
            v.finish();
        }
        v.begin();
        let (s, r) = v.observe("a", "loop", 40.0, 2., false);
        assert!((s - 50.).abs() < 1e-8);
        assert!(r > 1.25 && r < 2.);
        assert_eq!(resume_frame(0.75, 48_000, 20_000), 16_000);
        assert_eq!(v.observe("a", "different", 40.0, 1., false), (0., 1.));
        v.begin();
        v.finish();
        assert_eq!(v.len(), 0);
        v.begin();
        v.observe("old", "loop", 41., 1., false);
        v.reset(Some(2));
        assert_eq!(v.len(), 0);
        assert_eq!(v.observe("old", "loop", 42., 1., false), (0., 1.));
    }
    #[test]
    fn smooth_distance_suppression() {
        assert_eq!(horizon(0., 200.), 1.);
        assert_eq!(horizon(160., 200.), 1.);
        assert!((horizon(180., 200.) - 0.5).abs() < 1e-5);
        assert_eq!(horizon(200., 200.), 0.);
        assert_eq!(horizon(f64::INFINITY, 200.), 0.);
    }
}
