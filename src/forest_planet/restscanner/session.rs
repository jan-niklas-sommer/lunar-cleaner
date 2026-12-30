//! Bound to one committed E249 world/role/session. Changes are hints for
//! invalidation only: every amount is re-read from FrostSurface on demand.
use super::ground::{GroundScan, Window};
use crate::{
    global_coop_adapter::GuestFrostUpdate,
    global_map_adapter::{GlobalMapAdapter, GlobalMapFrame, MapPlayerPose},
    global_session_bridge::{GlobalSessionBridge, SessionFrameAuthority, SessionRole, SessionTick},
    save::ForestWorldIdentity,
    thaw::{FrostSurface, ThawDelta},
};
use bevy::math::DVec3;

// Above this many changes use a progressive local rebuild. Do not copy,
// sort or retain a whole vehicle-/automation-sized batch in the UI.
const KEY_LIMIT: usize = 512;

// A frame-local, bounded invalidation mailbox, not an authority or a new
// replicated ledger. Only the canonical external observer may append here.
#[derive(Default)]
pub(crate) struct ExternalChanges {
    entries: Vec<(u64, Vec<crate::thaw::FrostTileKey>)>,
    keys: usize,
    invalid: bool,
}
impl ExternalChanges {
    pub(crate) fn record(&mut self, read: &crate::global_session_bridge::ExternalGroundRead<'_>) {
        if self.invalid { return; }
        let count = read.delta.changed_tiles.len();
        if self.entries.len() >= KEY_LIMIT || count > KEY_LIMIT.saturating_sub(self.keys)
            || read.delta.radius_m != read.after.radius_m()
            || read.delta.face_resolution != read.after.face_resolution()
        {
            self.entries.clear();
            self.invalid = true;
            return;
        }
        self.keys += count;
        self.entries.push((read.sequence, read.delta.changed_tiles.iter().map(|t| t.key).collect()));
    }
    pub(crate) fn apply(self, slot: &mut Option<Survey>, bridge: &GlobalSessionBridge) -> bool {
        let Some(survey) = slot.as_mut() else { return false; };
        if !self.invalid && self.entries.is_empty() { return false; }
        // Current source can be ahead when a direct tick follows a robot
        // receipt; Survey::observe checks that remaining exact sequence.
        if self.invalid || !survey.same(bridge) || survey.role == SessionRole::Guest {
            *slot = None;
            return true;
        }
        let latest = bridge.source_sequence().expect("confirmed source");
        for (sequence, keys) in self.entries {
            if survey.seq.checked_add(1) != Some(sequence) || sequence > latest {
                *slot = None;
                return true;
            }
            for key in keys { survey.invalidate(key, sequence); }
            survey.seq = sequence;
        }
        true
    }
}
pub const NODE_BUDGET: usize = 512;

#[derive(Debug)]
pub struct Survey {
    world: ForestWorldIdentity,
    role: SessionRole,
    network: Option<crate::replica::WorldIdentity>,
    guest: Option<u64>,
    seq: u64,
    ground: GroundScan,
    local_revision: u64,
    lens: Option<Window>,
    lens_revision: u64,
}

impl Survey {
    pub fn new(bridge: &GlobalSessionBridge, origin: DVec3, radius_m: f64) -> Result<Self, String> {
        let surface = confirmed(bridge).ok_or("no current confirmed FrostSurface")?;
        Ok(Self {
            world: bridge.profile().identity().clone(),
            role: bridge.role(),
            network: bridge.network_world(),
            guest: bridge.guest_session(),
            seq: bridge.source_sequence().ok_or("missing source sequence")?,
            ground: GroundScan::new(surface, origin, radius_m)?,
            local_revision: 0,
            lens: None,
            lens_revision: 0,
        })
    }

    fn same(&self, bridge: &GlobalSessionBridge) -> bool {
        self.role == bridge.role()
            && self.network == bridge.network_world()
            && self.guest == bridge.guest_session()
            && &self.world == bridge.profile().identity()
            && confirmed(bridge).is_some()
    }
    pub fn is_current(&self, bridge: &GlobalSessionBridge) -> bool {
        self.same(bridge) && Some(self.seq) == bridge.source_sequence()
    }
    pub fn read(&self, bridge: &GlobalSessionBridge) -> Option<&GroundScan> {
        self.is_current(bridge).then_some(&self.ground)
    }
    pub fn step(&mut self, bridge: &GlobalSessionBridge) -> Result<usize, String> {
        let surface = confirmed(bridge)
            .filter(|_| self.is_current(bridge))
            .ok_or("stale scan")?;
        self.ground.step(surface, NODE_BUDGET)
    }

    pub fn local_revision(&self) -> u64 {
        self.local_revision
    }
    pub fn lens_revision(&self) -> u64 {
        self.lens_revision
    }
    pub fn watch(
        &mut self,
        surface: &FrostSurface,
        view: Option<(DVec3, f64)>,
    ) -> Result<(), String> {
        self.lens = view
            .map(|(center, r)| Window::new(surface, center, r))
            .transpose()?;
        Ok(())
    }
    fn invalidate(&mut self, key: crate::thaw::FrostTileKey, seq: u64) {
        if self.ground.invalidate(key) {
            self.local_revision = seq;
        }
        // A loupe close to the window edge may extend beyond the survey.
        if self.lens.is_some_and(|lens| lens.intersects(key)) {
            self.lens_revision = seq;
        }
    }

    /// Synchronous owner callback for accepted, non-direct fleet/robot work.
    /// A missing callback cannot leave a clean stale sector visible: step and
    /// read additionally compare the final committed source sequence.
    pub fn changed(&mut self, after: &FrostSurface, sequence: u64, delta: &ThawDelta) -> bool {
        if sequence != self.seq.saturating_add(1)
            || sequence <= self.seq
            || delta.changed_tiles.len() > KEY_LIMIT
            || delta.radius_m != after.radius_m()
            || delta.face_resolution != after.face_resolution()
            || self.world.radius_m != after.radius_m()
        {
            return false;
        }
        for tile in &delta.changed_tiles {
            self.invalidate(tile.key, sequence);
        }
        self.seq = sequence;
        true
    }

    /// False means discard the view. Never continue across a fault, full
    /// replacement, lost receipt, unsupported actor or unbounded update.
    fn apply(&mut self, bridge: &GlobalSessionBridge, tick: &SessionTick) -> bool {
        if !self.same(bridge) || tick.authority_fault.is_some() {
            return false;
        }
        let Some(seq) = bridge.source_sequence() else {
            return false;
        };
        let Some(after) = bridge.surface() else {
            return false;
        };
        if seq < self.seq {
            return false;
        }
        match (&tick.authority, self.role) {
            (SessionFrameAuthority::Guest { network, .. }, SessionRole::Guest) => {
                // E249 proves continuity within this poll. Also bind its first
                // applied delta to *our* frontier in case a poll was missed.
                let mut expected = self.seq;
                for event in &network.events {
                    if let crate::preview_coop::GuestEvent::Delta { sequence, .. } = event {
                        if expected.checked_add(1) != Some(*sequence) {
                            return false;
                        }
                        expected = *sequence;
                    }
                }
                if expected != seq {
                    return false;
                }
                match &network.frost_update {
                    GuestFrostUpdate::Full => return false,
                    GuestFrostUpdate::Unchanged => self.seq = seq,
                    GuestFrostUpdate::ChangedKeys(keys) if keys.len() <= KEY_LIMIT => {
                        for &key in keys {
                            self.invalidate(key, seq);
                        }
                        self.seq = seq;
                    }
                    GuestFrostUpdate::ChangedKeys(_) => return false,
                }
            }
            (SessionFrameAuthority::Solo(_), SessionRole::Solo)
            | (SessionFrameAuthority::Host { .. }, SessionRole::Host) => {
                if seq == self.seq {
                    return true;
                }
                let Ok(receipts) = tick.confirmed_direct_receipts() else {
                    return false;
                };
                let mut available = KEY_LIMIT;
                for r in receipts {
                    let Some(left) = available.checked_sub(r.delta.changed_tiles.len()) else {
                        return false;
                    };
                    available = left;
                    if !self.changed(after, r.sequence, r.delta) {
                        return false;
                    }
                }
            }
            _ => return false,
        }
        self.seq == seq
    }

    /// Notice of confirmed operations after the authority tick. Returns true
    /// when the disposable list/map must be redrawn. Dropped work is not a
    /// "clear" result. On the next active frame start a fresh bounded scan.
    pub fn observe(
        slot: &mut Option<Self>,
        bridge: &GlobalSessionBridge,
        tick: &SessionTick,
    ) -> bool {
        let Some(state) = slot.as_mut() else {
            return false;
        };
        let before = state.seq;
        if state.apply(bridge, tick) {
            return state.seq != before;
        }
        *slot = None;
        true
    }
}

pub fn confirmed(bridge: &GlobalSessionBridge) -> Option<&FrostSurface> {
    if bridge.fault().is_some()
        || bridge.source_sequence().is_none()
        || bridge.role() == SessionRole::Guest && bridge.guest_session().is_none()
    {
        return None;
    }
    // Selected paged Guest must see the actual same-cut Story and Object
    // lanes as well as a published Ground surface. No incomplete page may
    // be shown as untouched or fully clear.
    if bridge.role() == SessionRole::Guest && bridge.paged_ground_selected()
        && (bridge.guest_story_view().map(|story| story.last_source_sequence()) != bridge.source_sequence()
            || bridge.confirmed_object_read().is_none())
    {
        return None;
    }
    bridge.surface()
}

/// All planet and village quantities come only from the existing E265 map
/// adapter. An absent guest story must never become a synthetic "0 m²".
pub fn map_frame(
    adapter: &GlobalMapAdapter,
    bridge: &GlobalSessionBridge,
    pose: MapPlayerPose,
) -> Option<GlobalMapFrame> {
    let surface = confirmed(bridge)?;
    let seq = bridge.source_sequence()?;
    match bridge.role() {
        SessionRole::Guest => adapter.guest_frame(surface, bridge.guest_story_view()?, pose),
        _ => adapter.host_frame(surface, bridge.story()?, pose),
    }
    .ok()
    .filter(|f| f.source_sequence == seq)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
