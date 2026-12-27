//! E184: pure, read-only interpretation of the supplied game state.
//! No player actions, timers, simulation, loading percent or persistence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Solo,
    Host,
    Guest,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Loading {
    Terrain,
    Assets,
    HostSnapshot,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Delivered {
    pub role: Role,
    pub connected: bool,
    pub has_used_breath: bool,
    pub first_payout_received: bool,
    pub first_tool_purchased: bool,
    pub loading: Option<Loading>,
    /// Equivalent native HUD/tutorial already presenting guidance.
    pub native_hint_active: bool,
    /// Existing hints preference: false hides this optional guide, without erasing its memory.
    pub guide_enabled: bool,
    /// Existing independent E149 aesthetic companion preference.
    pub mascot_enabled: bool,
    pub reduce_motion: bool,
}
impl Default for Delivered {
    fn default() -> Self {
        Self {
            role: Role::Solo,
            connected: false,
            has_used_breath: false,
            first_payout_received: false,
            first_tool_purchased: false,
            loading: None,
            native_hint_active: false,
            guide_enabled: true,
            mascot_enabled: true,
            reduce_motion: false,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Breath,
    Payout,
    Purchase,
    CoopHost,
    CoopGuest,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Presentation {
    Hidden,
    Resume,
    Hint(Step),
    Complete,
    Loading(Loading),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Skip,
    Repeat,
    AcknowledgeCoop,
}
#[derive(Clone, Debug, Default)]
pub struct Guide {
    state: Delivered,
    skipped: bool,
    coop_ack: bool,
}
impl Guide {
    pub fn from_snapshot(state: Delivered, skipped: bool) -> Self {
        Self {
            state,
            skipped,
            coop_ack: false,
        }
    }
    pub fn deliver(&mut self, snapshot: Delivered) {
        if snapshot.role != self.state.role || snapshot.connected != self.state.connected {
            self.coop_ack = false;
        }
        self.state = snapshot;
    }
    pub fn state(&self) -> Delivered {
        self.state
    }
    pub fn skipped(&self) -> bool {
        self.skipped
    }
    /// Pure presentation; gameplay never waits for a dialog or acknowledgment.
    pub fn presentation(&self) -> Presentation {
        if let Some(l) = self.state.loading {
            return Presentation::Loading(l);
        }
        if !self.state.guide_enabled || self.state.native_hint_active {
            return Presentation::Hidden;
        }
        if self.skipped {
            return Presentation::Resume;
        }
        if self.state.connected && self.state.role == Role::Guest && !self.coop_ack {
            return Presentation::Hint(Step::CoopGuest);
        }
        if !self.state.has_used_breath
            && !self.state.first_payout_received
            && !self.state.first_tool_purchased
        {
            return Presentation::Hint(Step::Breath);
        }
        if !self.state.first_payout_received && !self.state.first_tool_purchased {
            return Presentation::Hint(Step::Payout);
        }
        if !self.state.first_tool_purchased {
            return Presentation::Hint(Step::Purchase);
        }
        if self.state.connected && self.state.role == Role::Host && !self.coop_ack {
            return Presentation::Hint(Step::CoopHost);
        }
        Presentation::Complete
    }
    /// UI choices affect the optional local guide only. No fake advancement.
    pub fn choose(&mut self, choice: Choice) {
        match (choice, self.presentation()) {
            (Choice::Skip, Presentation::Hint(_) | Presentation::Complete) => self.skipped = true,
            (Choice::Repeat, Presentation::Resume | Presentation::Complete) => {
                self.skipped = false;
                self.coop_ack = false;
            }
            (Choice::AcknowledgeCoop, Presentation::Hint(Step::CoopHost | Step::CoopGuest)) => {
                self.coop_ack = true
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delivery_only_advances() {
        let mut g = Guide::default();
        assert_eq!(g.presentation(), Presentation::Hint(Step::Breath));
        g.choose(Choice::AcknowledgeCoop);
        assert_eq!(g.presentation(), Presentation::Hint(Step::Breath));
        let mut s = g.state();
        s.has_used_breath = true;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hint(Step::Payout));
        s.first_payout_received = true;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hint(Step::Purchase));
        s.first_tool_purchased = true;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Complete);
    }
    #[test]
    fn late_guest_no_replay() {
        let mut s = Delivered {
            role: Role::Guest,
            connected: true,
            has_used_breath: false,
            first_payout_received: true,
            first_tool_purchased: true,
            ..Default::default()
        };
        let mut g = Guide::from_snapshot(s, false);
        assert_eq!(g.presentation(), Presentation::Hint(Step::CoopGuest));
        g.choose(Choice::AcknowledgeCoop);
        assert_eq!(g.presentation(), Presentation::Complete);
        s.connected = false;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Complete);
        s.connected = true;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hint(Step::CoopGuest));
    }
    #[test]
    fn skip_and_repeat_preserve_authority() {
        let mut g = Guide::default();
        g.choose(Choice::Skip);
        assert_eq!(g.presentation(), Presentation::Resume);
        let mut s = g.state();
        s.first_tool_purchased = true;
        g.deliver(s);
        g.choose(Choice::Repeat);
        assert_eq!(g.presentation(), Presentation::Complete);
        assert!(g.state().first_tool_purchased);
    }
    #[test]
    fn loading_never_delays_or_claims_progress() {
        let mut g = Guide::default();
        let mut s = g.state();
        s.loading = Some(Loading::Assets);
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Loading(Loading::Assets));
        g.choose(Choice::Skip);
        s.loading = None;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hint(Step::Breath));
        assert!(!g.skipped());
    }
    #[test]
    fn native_guidance_precedence_and_preference() {
        let mut g = Guide::default();
        let mut s = g.state();
        s.native_hint_active = true;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hidden);
        s.native_hint_active = false;
        s.mascot_enabled = false;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hint(Step::Breath));
        s.guide_enabled = false;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hidden);
        s.loading = Some(Loading::Terrain);
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Loading(Loading::Terrain));
        s.loading = None;
        s.guide_enabled = true;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hint(Step::Breath));
    }
    #[test]
    fn host_coop_ack_then_reconnect() {
        let mut s = Delivered {
            role: Role::Host,
            connected: true,
            has_used_breath: true,
            first_payout_received: true,
            first_tool_purchased: true,
            ..Default::default()
        };
        let mut g = Guide::from_snapshot(s, false);
        assert_eq!(g.presentation(), Presentation::Hint(Step::CoopHost));
        g.choose(Choice::AcknowledgeCoop);
        assert_eq!(g.presentation(), Presentation::Complete);
        s.connected = false;
        g.deliver(s);
        s.connected = true;
        g.deliver(s);
        assert_eq!(g.presentation(), Presentation::Hint(Step::CoopHost));
    }
}
