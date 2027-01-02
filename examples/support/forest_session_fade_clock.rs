//! Timing shared by native asset/terrain presenters that use the stock visibility-range palette.
//!
//! The single canonical LOD remains the caller's responsibility. In particular this is not
//! a scheduler: it neither starts a transition nor holds a scene alive. A caller supplies the
//! start time of its already admitted, ready pair and the current time from the *same* clock.

/// Exact transition length used by the existing native E256 presenters.
const DURATION_S: f64 = 0.24;

/// Phase zero can CPU-cull the only shadow caster at close range. The native presenters keep
/// the incoming canonical caster and suppress the outgoing shadow, so start at phase one.
pub(crate) const FIRST_INCOMING: f32 = 1.0 / 16.0;

/// Eased incoming coverage for the existing 4x4 dither palette, while both drawables may
/// overlap. At or after the deadline, or on an invalid observation, restore the single
/// fully visible canonical drawable. Never submit the last fractional range indefinitely.
///
/// No frame count, retained state, per-object allocation, camera distance or material clone.
#[inline]
pub(crate) fn sample(started_s: f64, now_s: f64) -> Option<f32> {
    let elapsed = now_s - started_s;
    if !started_s.is_finite() || started_s < 0.0 || !(0.0..DURATION_S).contains(&elapsed) {
        return None;
    }
    let u = (elapsed / DURATION_S) as f32;
    Some((u * u * (3.0 - 2.0 * u)).max(FIRST_INCOMING))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_end_and_skipped_deadline_both_restore_canonical() {
        assert_eq!(sample(0.0, 0.0), Some(FIRST_INCOMING));
        assert_eq!(sample(0.0, DURATION_S / 2.0), Some(0.5));
        assert!(sample(0.0, DURATION_S.next_down()).is_some());
        assert_eq!(sample(0.0, DURATION_S), None);
        assert_eq!(sample(0.0, 9.0), None);
    }

    #[test]
    fn multiple_frame_rates_never_reverse_or_enter_phase_zero() {
        for hz in [24, 30, 60, 120, 240] {
            let mut last = FIRST_INCOMING;
            let mut finished = false;
            for frame in 0..=hz {
                match sample(100.0, 100.0 + f64::from(frame) / f64::from(hz)) {
                    Some(p) => {
                        assert!(!finished);
                        assert!((last..=1.0).contains(&p));
                        assert!((1..=15).contains(&((p * 16.0) as u8).min(15)));
                        last = p;
                    }
                    None => finished = true,
                }
            }
            assert!(finished);
        }
    }

    #[test]
    fn invalid_or_pre_start_clock_never_leaves_a_partial_draw() {
        for (start, now) in [
            (-1.0, -0.9),
            (1.0, 0.999),
            (f64::NAN, 1.0),
            (1.0, f64::NAN),
            (0.0, f64::INFINITY),
            (f64::INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, 0.0),
        ] {
            assert_eq!(sample(start, now), None);
        }
    }
}
