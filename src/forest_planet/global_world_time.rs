//! One confirmed authority-time contract for ForestSurfaceV1.
//! No Bevy wall clock, secondary weather phase, network frame clock or save by itself.
//! The existing Solo/Host owner advances exactly once per successful simulated frame.
use serde::{Deserialize, Serialize};

pub const WORLD_TICK_HZ: u32 = 30;
const TIME_VERSION: u16 = 1;
const MAX_TICK: u64 = (1_u64 << 53) - 1; // exact E127 f64 phase range
pub const MAX_CONFIRMED_DT_S: f64 = 1.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldTimeSnapshot {
    pub version: u16,
    pub authority_profile: u64,
    pub confirmed_frame: u64,
    pub phase_tick: u64,
    /// Fractional phase in [0,1), stored as exact bits for cold resume.
    pub carry_bits: u64,
}
impl WorldTimeSnapshot {
    pub fn validate(self, expected_profile: u64) -> Result<(), &'static str> {
        let carry = f64::from_bits(self.carry_bits);
        let max_phase = self.confirmed_frame.saturating_mul(u64::from(WORLD_TICK_HZ));
        if self.version != TIME_VERSION || expected_profile == 0
            || self.authority_profile != expected_profile
            || self.phase_tick > MAX_TICK
            || !carry.is_finite() || !(0.0..1.0).contains(&carry)
            || (carry == 0.0 && self.carry_bits != 0)
            || self.phase_tick > max_phase || (self.phase_tick == max_phase && carry != 0.0)
            || (self.confirmed_frame == 0 && (self.phase_tick != 0 || carry != 0.0))
        {
            return Err("invalid/foreign confirmed WorldTime snapshot");
        }
        Ok(())
    }

    /// Save successor may not lose elapsed time even if no new area was paid.
    /// Old checkpoint with no time is not a fabricated zero-time witness.
    pub fn validate_successor(self, next: Self) -> Result<(), &'static str> {
        self.validate(self.authority_profile)?;
        next.validate(self.authority_profile)?;
        if next.confirmed_frame < self.confirmed_frame || next.phase_tick < self.phase_tick
            || (next.phase_tick == self.phase_tick
                && f64::from_bits(next.carry_bits) < f64::from_bits(self.carry_bits))
            || (next.confirmed_frame == self.confirmed_frame && next != self)
            || {
                let whole = next.phase_tick - self.phase_tick;
                let bounded = (next.confirmed_frame - self.confirmed_frame)
                    .saturating_mul(u64::from(WORLD_TICK_HZ));
                whole > bounded || (whole == bounded
                    && f64::from_bits(next.carry_bits) > f64::from_bits(self.carry_bits))
            }
        {
            return Err("confirmed WorldTime frontier rollback or impossible successor");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConfirmedWorldFrame {
    pub frame: u64,
    pub phase_tick: u64,
    pub fixed_tick_hz: u32,
    pub simulated_dt_s: f64,
}

/// This object belongs to the single authoritative session lifecycle.
/// Guest/render code receives only the validated confirmed snapshot.
pub struct GlobalWorldTime {
    state: WorldTimeSnapshot,
}
impl GlobalWorldTime {
    pub fn fresh(authority_profile: u64) -> Result<Self, &'static str> {
        Self::restore(authority_profile, WorldTimeSnapshot {
            version: TIME_VERSION, authority_profile, confirmed_frame: 0,
            phase_tick: 0, carry_bits: 0,
        })
    }

    pub fn restore(expected_profile: u64, state: WorldTimeSnapshot) -> Result<Self, &'static str> {
        state.validate(expected_profile)?;
        Ok(Self { state })
    }

    pub fn snapshot(&self) -> WorldTimeSnapshot { self.state }
    pub fn next_frame(&self) -> Result<u64, &'static str> {
        self.state.confirmed_frame.checked_add(1).ok_or("world frame exhausted")
    }

    /// Call after the actual owner's completed transaction/tick, using its
    /// simulated dt (not input, render delta or time since process start).
    /// Frame serial is an idempotence frontier, not a phase clock; a paused
    /// frame with dt=0 may advance serial without advancing weather.
    pub fn advance_confirmed(
        &mut self,
        expected_frame: u64,
        simulated_dt_s: f64,
    ) -> Result<ConfirmedWorldFrame, &'static str> {
        if expected_frame != self.next_frame()? || !simulated_dt_s.is_finite()
            || !(0.0..=MAX_CONFIRMED_DT_S).contains(&simulated_dt_s)
        {
            return Err("nonconsecutive or invalid confirmed WorldTime frame");
        }
        let old_carry = f64::from_bits(self.state.carry_bits);
        // Split the elapsed integral part before adding fractional carry. This
        // avoids losing phase precision to a large sum at the maximum dt.
        let ticks = simulated_dt_s * f64::from(WORLD_TICK_HZ);
        let full = ticks.floor() as u64;
        let fraction = old_carry + (ticks - full as f64);
        let whole = full + fraction.floor() as u64;
        let mut carry = fraction - fraction.floor();
        if whole == u64::from(WORLD_TICK_HZ) {
            // At the exact physical bound, sub-ULP addition rounding may not
            // create elapsed fractional phase beyond the old carry.
            carry = carry.min(old_carry);
        }
        let phase_tick = self.state.phase_tick.checked_add(whole)
            .filter(|t| *t <= MAX_TICK).ok_or("world phase exhausted")?;
        let next = WorldTimeSnapshot {
            confirmed_frame: expected_frame, phase_tick,
            carry_bits: if carry == 0.0 { 0 } else { carry.to_bits() },
            ..self.state
        };
        self.state.validate_successor(next)?;
        self.state = next;
        Ok(ConfirmedWorldFrame {
            frame: expected_frame, phase_tick, fixed_tick_hz: WORLD_TICK_HZ,
            simulated_dt_s,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_and_subtick_are_not_receipt_dedup_keys() {
        let mut clock = GlobalWorldTime::fresh(7).unwrap();
        let a = clock.advance_confirmed(1, 0.0).unwrap();
        let b = clock.advance_confirmed(2, 1.0/60.0).unwrap();
        let c = clock.advance_confirmed(3, 1.0/60.0).unwrap();
        assert_eq!((a.phase_tick,b.phase_tick,c.phase_tick),(0,0,1));
        assert_eq!(a.frame+2,c.frame);
        let before = clock.snapshot();
        assert!(clock.advance_confirmed(3,0.5).is_err());
        assert_eq!(clock.snapshot(),before);
    }
    #[test]
    fn cold_resume_bit_exact_and_no_rollback() {
        let mut clock = GlobalWorldTime::fresh(11).unwrap();
        clock.advance_confirmed(1,0.017).unwrap();
        let cp = clock.snapshot();
        let mut restored = GlobalWorldTime::restore(11, cp).unwrap();
        let a = clock.advance_confirmed(2,0.071).unwrap();
        let b = restored.advance_confirmed(2,0.071).unwrap();
        assert_eq!(a,b);
        assert_eq!(clock.snapshot(),restored.snapshot());
        assert!(restored.snapshot().validate_successor(cp).is_err());
        assert!(GlobalWorldTime::restore(12,cp).is_err());
    }
    #[test]
    fn rejects_fractional_elapsed_over_budget_even_with_valid_absolute_phase() {
        let clock = GlobalWorldTime::fresh(5).unwrap();
        let start = clock.snapshot();
        let over_absolute = WorldTimeSnapshot { confirmed_frame: 1, phase_tick: 30,
            carry_bits: 0.25f64.to_bits(), ..start };
        assert!(over_absolute.validate(5).is_err());
        let old = WorldTimeSnapshot { confirmed_frame: 2, phase_tick: 1,
            carry_bits: 0.25f64.to_bits(), ..start };
        let over = WorldTimeSnapshot { confirmed_frame: 3, phase_tick: 31,
            carry_bits: 0.5f64.to_bits(), ..old };
        assert!(over.validate(5).is_ok());
        assert!(old.validate_successor(over).is_err());
        assert!(old.validate_successor(WorldTimeSnapshot {phase_tick:32, ..over}).is_err());
        assert!(old.validate_successor(WorldTimeSnapshot {carry_bits:old.carry_bits, ..over}).is_ok());
    }
    #[test]
    fn corrupted_and_invalid_dt_do_not_advance() {
        let mut clock = GlobalWorldTime::fresh(5).unwrap();
        let cp = clock.snapshot();
        assert!(clock.advance_confirmed(1,f64::NAN).is_err());
        assert!(clock.advance_confirmed(1,1.1).is_err());
        assert_eq!(clock.snapshot(),cp);
        let invalid = WorldTimeSnapshot { carry_bits: f64::NAN.to_bits(), ..cp };
        assert!(invalid.validate(5).is_err());
    }
}
