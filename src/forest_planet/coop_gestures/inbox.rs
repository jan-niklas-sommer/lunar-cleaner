//! Bounded transient reads on the existing authenticated V8 action path.
//! The native Host evaluates intent, consent and timing. Neither endpoint
//! advances a payment, movement, or equipment sequence here.
use super::{
    GuestActionRequest, HostActionReply, MAX_POLL_EVENTS, PreviewCoopGuest, PreviewCoopHost,
};
use crate::transport::{
    self, SessionBinding,
    gesture_wire::{Command, Snapshot},
};

impl PreviewCoopHost {
    pub(super) fn invalidate_gestures(&mut self) {
        self.gesture_commands.clear();
        self.gesture_generation = self.gesture_generation.wrapping_add(1);
    }

    /// A resume can retire the entire control grant inside a single poll
    /// without changing the authenticated binding. Do not lose that edge.
    pub(crate) fn gesture_generation(&self, binding: SessionBinding) -> Option<u64> {
        self.gesture_connection(binding)?;
        Some(self.gesture_generation)
    }

    fn gesture_connection(&self, binding: SessionBinding) -> Option<u64> {
        let (connection, current) = self.active?;
        (current == binding
            && !self.local_split_selected()
            && self.link.alive()
            && self.industry_topology_control_ready(binding))
        .then_some(connection)
    }

    pub(super) fn receive_gesture_command(&mut self, binding: SessionBinding, command: Command) {
        // One full poll, in order. Never grow a backlog on paused clients.
        if self.gesture_connection(binding).is_some()
            && self.gesture_commands.len() < MAX_POLL_EVENTS
        {
            self.gesture_commands.push_back(command);
        }
    }

    pub(crate) fn take_gesture_command(&mut self, binding: SessionBinding) -> Option<Command> {
        self.gesture_connection(binding)?;
        self.gesture_commands.pop_front()
    }

    pub(crate) fn publish_gestures(&self, binding: SessionBinding, snapshot: Snapshot) -> bool {
        let Some(id) = self.gesture_connection(binding) else {
            return false;
        };
        transport::encode_action_reply(binding, HostActionReply::Gesture(snapshot))
            .is_ok_and(|bytes| self.link.try_send_action_reply(id, bytes))
    }
}

impl PreviewCoopGuest {
    pub(super) fn receive_gesture_snapshot(&mut self, binding: SessionBinding, snapshot: Snapshot) {
        // Keep the latest full image even during same-session recovery.
        // Only the read is gated, so a change sent once cannot be lost.
        if self.binding == Some(binding)
            && self
                .gesture_snapshot
                .is_none_or(|s| snapshot.revision > s.revision)
        {
            self.gesture_snapshot = Some(snapshot);
        }
    }

    fn gestures_ready(&self, binding: SessionBinding) -> bool {
        self.binding == Some(binding)
            && !self.recovering
            && self.link.alive()
            && self.industry_topology_control_ready()
            // Host speaks first. An older Host must never receive a new
            // request variant, even after a previous compatible session.
            && self.gesture_snapshot.is_some()
    }

    pub(crate) fn take_gesture_snapshot(&mut self, binding: SessionBinding) -> Option<Snapshot> {
        let snapshot = self.gesture_snapshot?;
        if !self.gestures_ready(binding) || snapshot.revision <= self.gesture_consumed {
            return None;
        }
        self.gesture_consumed = snapshot.revision;
        Some(snapshot)
    }

    pub(crate) fn send_gesture_command(&self, binding: SessionBinding, command: Command) -> bool {
        self.gestures_ready(binding)
            && transport::encode_action_request(binding, GuestActionRequest::Gesture(command))
                .is_ok_and(|bytes| self.link.try_send_action_subscription(1, bytes))
    }
}
