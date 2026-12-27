//! E181 edit transaction for the UI, not an input map or persistence layer.
//! The caller (E121) supplies the actions, defaults, device labels and revision.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Device {
    KeyboardMouse,
    Controller,
}
impl Device {
    pub const ALL: [Self; 2] = [Self::KeyboardMouse, Self::Controller];
    pub const fn index(self) -> usize {
        match self {
            Self::KeyboardMouse => 0,
            Self::Controller => 1,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Alternative {
    Primary,
    Secondary,
}
impl Alternative {
    pub const ALL: [Self; 2] = [Self::Primary, Self::Secondary];
    pub const fn index(self) -> usize {
        match self {
            Self::Primary => 0,
            Self::Secondary => 1,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Token {
    pub device: Device,
    pub code: String,
}
impl Token {
    pub fn new(device: Device, code: impl Into<String>) -> Self {
        Self {
            device,
            code: code.into(),
        }
    }
}
pub type Pair = [Option<Token>; 2];
pub type DevicePairs = [Pair; 2];

/// Contexts that can be simultaneously active must share a bit. E121 decides
/// the context overlap matrix; the UI does not infer a game's active modes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope(pub u64);
impl Scope {
    pub fn overlaps(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}
#[derive(Clone, Debug)]
pub struct ActionSpec {
    pub id: String,
    pub group_key: String,
    pub label_key: String,
    pub scope: Scope,
    pub defaults: DevicePairs,
    /// Optional invariant: prevent removal of the final binding on a device.
    pub required: [bool; 2],
}
#[derive(Clone, Debug)]
pub struct SuppliedAction {
    pub spec: ActionSpec,
    pub assigned: DevicePairs,
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Slot {
    pub action: String,
    pub device: Device,
    pub alternative: Alternative,
}
impl Slot {
    pub fn new(action: &str, device: Device, alternative: Alternative) -> Self {
        Self {
            action: action.to_owned(),
            device,
            alternative,
        }
    }
}
pub type Assignments = BTreeMap<String, DevicePairs>;
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Conflict {
    pub target: Slot,
    pub candidate: Token,
    pub others: Vec<Slot>,
    pub can_swap: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Change {
    pub slot: Slot,
    pub from: Option<Token>,
    pub to: Option<Token>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub based_on_revision: u64,
    pub changes: Vec<Change>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CaptureResult {
    NoChange,
    Applied,
    Conflict(Conflict),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EditError {
    UnknownSlot,
    WrongDevice,
    InvalidToken,
    NotCapturing,
    ConflictPending,
    NoConflict,
    SwapUnavailable,
    ConflictingDraft,
    RequiredBinding,
    InvalidSource,
}

#[derive(Clone, Debug)]
pub struct BindingEditor {
    rev: u64,
    ordered: Vec<ActionSpec>,
    original: Assignments,
    draft: Assignments,
    device: Device,
    capture: Option<Slot>,
    conflict: Option<Conflict>,
}
impl BindingEditor {
    pub fn from_snapshot(revision: u64, rows: Vec<SuppliedAction>) -> Result<Self, EditError> {
        if rows.is_empty() {
            return Err(EditError::InvalidSource);
        }
        let mut ordered = Vec::new();
        let mut original = BTreeMap::new();
        let mut defaults = BTreeMap::new();
        for row in rows {
            let s = row.spec;
            if s.id.trim().is_empty()
                || s.group_key.trim().is_empty()
                || s.label_key.trim().is_empty()
                || s.scope.0 == 0
                || original.contains_key(&s.id)
            {
                return Err(EditError::InvalidSource);
            }
            original.insert(s.id.clone(), row.assigned);
            defaults.insert(s.id.clone(), s.defaults.clone());
            ordered.push(s);
        }
        let editor = Self {
            rev: revision,
            ordered,
            original: original.clone(),
            draft: original,
            device: Device::KeyboardMouse,
            capture: None,
            conflict: None,
        };
        // An existing duplicate current assignment may be presented for repair,
        // but the supplied defaults must never reset to an invalid state.
        editor.validate_structure(&editor.original)?;
        editor.validate_all(&defaults)?;
        Ok(editor)
    }
    pub fn actions(&self) -> &[ActionSpec] {
        &self.ordered
    }
    pub fn active_device(&self) -> Device {
        self.device
    }
    pub fn capture_slot(&self) -> Option<&Slot> {
        self.capture.as_ref()
    }
    pub fn pending(&self) -> Option<&Conflict> {
        self.conflict.as_ref()
    }
    pub fn dirty(&self) -> bool {
        self.draft != self.original
    }
    pub fn draft(&self) -> &Assignments {
        &self.draft
    }
    pub fn current(&self, slot: &Slot) -> Result<Option<&Token>, EditError> {
        self.value(&self.draft, slot)
    }
    fn spec(&self, id: &str) -> Result<&ActionSpec, EditError> {
        self.ordered
            .iter()
            .find(|r| r.id == id)
            .ok_or(EditError::UnknownSlot)
    }
    fn value<'a>(&self, map: &'a Assignments, slot: &Slot) -> Result<Option<&'a Token>, EditError> {
        Ok(
            map.get(&slot.action).ok_or(EditError::UnknownSlot)?[slot.device.index()]
                [slot.alternative.index()]
            .as_ref(),
        )
    }
    fn put(map: &mut Assignments, slot: &Slot, value: Option<Token>) -> Result<(), EditError> {
        map.get_mut(&slot.action).ok_or(EditError::UnknownSlot)?[slot.device.index()]
            [slot.alternative.index()] = value;
        Ok(())
    }
    fn validate_token(slot: &Slot, token: &Token) -> Result<(), EditError> {
        if token.device != slot.device {
            return Err(EditError::WrongDevice);
        }
        if token.code.trim().is_empty()
            || token.code.len() > 96
            || token.code.chars().any(|c| c.is_control())
        {
            return Err(EditError::InvalidToken);
        }
        Ok(())
    }
    fn validate_structure(&self, map: &Assignments) -> Result<(), EditError> {
        if map.len() != self.ordered.len() {
            return Err(EditError::InvalidSource);
        }
        for a in &self.ordered {
            for d in Device::ALL {
                for alt in Alternative::ALL {
                    let slot = Slot::new(&a.id, d, alt);
                    if let Some(t) = self.value(map, &slot)? {
                        Self::validate_token(&slot, t)?
                    }
                }
            }
        }
        Ok(())
    }
    fn required_ok(&self, map: &Assignments) -> Result<(), EditError> {
        for a in &self.ordered {
            for device in Device::ALL {
                let p = &map[&a.id][device.index()];
                if a.required[device.index()] && p.iter().all(Option::is_none) {
                    return Err(EditError::RequiredBinding);
                }
            }
        }
        Ok(())
    }
    pub fn conflicts_in(
        &self,
        map: &Assignments,
        slot: &Slot,
        candidate: &Token,
    ) -> Result<Vec<Slot>, EditError> {
        let scope = self.spec(&slot.action)?.scope;
        let mut found = Vec::new();
        for a in &self.ordered {
            if !scope.overlaps(a.scope) {
                continue;
            }
            for alt in Alternative::ALL {
                let other = Slot::new(&a.id, slot.device, alt);
                if &other == slot {
                    continue;
                }
                if self.value(map, &other)?.is_some_and(|t| t == candidate) {
                    found.push(other)
                }
            }
        }
        Ok(found)
    }
    pub fn duplicate_slots(&self) -> Vec<Slot> {
        let mut dup = BTreeSet::new();
        for a in &self.ordered {
            for device in Device::ALL {
                for alt in Alternative::ALL {
                    let s = Slot::new(&a.id, device, alt);
                    if let Ok(Some(token)) = self.current(&s) {
                        if let Ok(conflicts) = self.conflicts_in(&self.draft, &s, token) {
                            if !conflicts.is_empty() {
                                dup.insert(s);
                                dup.extend(conflicts)
                            }
                        }
                    }
                }
            }
        }
        dup.into_iter().collect()
    }
    fn validate_all(&self, map: &Assignments) -> Result<(), EditError> {
        self.validate_structure(map)?;
        self.required_ok(map)?;
        for a in &self.ordered {
            for device in Device::ALL {
                for alt in Alternative::ALL {
                    let s = Slot::new(&a.id, device, alt);
                    if let Some(t) = self.value(map, &s)? {
                        if !self.conflicts_in(map, &s, t)?.is_empty() {
                            return Err(EditError::ConflictingDraft);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    pub fn switch_device(&mut self, device: Device) {
        self.abort_capture();
        self.device = device;
    }
    pub fn begin_capture(&mut self, slot: Slot) -> Result<(), EditError> {
        if slot.device != self.device {
            return Err(EditError::WrongDevice);
        }
        self.current(&slot)?;
        self.capture = Some(slot);
        self.conflict = None;
        Ok(())
    }
    pub fn abort_capture(&mut self) {
        self.capture = None;
        self.conflict = None;
    }
    pub fn offer(&mut self, token: Token) -> Result<CaptureResult, EditError> {
        if self.conflict.is_some() {
            return Err(EditError::ConflictPending);
        }
        let slot = self.capture.clone().ok_or(EditError::NotCapturing)?;
        Self::validate_token(&slot, &token)?;
        if self.current(&slot)?.is_some_and(|old| old == &token) {
            self.abort_capture();
            return Ok(CaptureResult::NoChange);
        }
        let others = self.conflicts_in(&self.draft, &slot, &token)?;
        if others.is_empty() {
            Self::put(&mut self.draft, &slot, Some(token))?;
            self.abort_capture();
            return Ok(CaptureResult::Applied);
        }
        let can_swap = self.swapped(&slot, &token, &others).is_ok();
        let c = Conflict {
            target: slot,
            candidate: token,
            others,
            can_swap,
        };
        self.conflict = Some(c.clone());
        Ok(CaptureResult::Conflict(c))
    }
    fn swapped(
        &self,
        target: &Slot,
        candidate: &Token,
        others: &[Slot],
    ) -> Result<Assignments, EditError> {
        if others.len() != 1 {
            return Err(EditError::SwapUnavailable);
        }
        let other = &others[0];
        let old = self.current(target)?.cloned();
        let mut next = self.draft.clone();
        Self::put(&mut next, target, Some(candidate.clone()))?;
        Self::put(&mut next, other, old.clone())?;
        self.required_ok(&next)?;
        // Validate both changed slots against every context, not merely the
        // original pair. An unrelated old duplicate may be repaired separately.
        for s in [target, other] {
            if let Some(t) = self.value(&next, s)? {
                if !self.conflicts_in(&next, s, t)?.is_empty() {
                    return Err(EditError::SwapUnavailable);
                }
            }
        }
        Ok(next)
    }
    pub fn swap(&mut self) -> Result<(), EditError> {
        let c = self.conflict.as_ref().ok_or(EditError::NoConflict)?;
        let next = self.swapped(&c.target, &c.candidate, &c.others)?;
        self.draft = next;
        self.abort_capture();
        Ok(())
    }
    pub fn clear(&mut self, slot: &Slot) -> Result<(), EditError> {
        if slot.device != self.device {
            return Err(EditError::WrongDevice);
        }
        if self.conflict.is_some() {
            return Err(EditError::ConflictPending);
        }
        let mut next = self.draft.clone();
        Self::put(&mut next, slot, None)?;
        self.required_ok(&next)?;
        self.draft = next;
        self.abort_capture();
        Ok(())
    }
    pub fn reset_device(&mut self) -> Result<(), EditError> {
        let device = self.device;
        let mut next = self.draft.clone();
        for a in &self.ordered {
            next.get_mut(&a.id).ok_or(EditError::UnknownSlot)?[device.index()] =
                a.defaults[device.index()].clone();
        }
        self.validate_structure(&next)?;
        self.required_ok(&next)?;
        self.draft = next;
        self.abort_capture();
        Ok(())
    }
    pub fn discard(&mut self) {
        self.draft = self.original.clone();
        self.abort_capture();
    }
    pub fn propose(&self) -> Result<Proposal, EditError> {
        if self.capture.is_some() || self.conflict.is_some() {
            return Err(EditError::ConflictPending);
        }
        self.validate_all(&self.draft)?;
        let mut changes = Vec::new();
        for a in &self.ordered {
            for device in Device::ALL {
                for alt in Alternative::ALL {
                    let slot = Slot::new(&a.id, device, alt);
                    let from = self.value(&self.original, &slot)?.cloned();
                    let to = self.current(&slot)?.cloned();
                    if from != to {
                        changes.push(Change { slot, from, to })
                    }
                }
            }
        }
        Ok(Proposal {
            based_on_revision: self.rev,
            changes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: &str, key: &str, pad: &str, scope: u64) -> SuppliedAction {
        let defaults = [
            [Some(Token::new(Device::KeyboardMouse, key)), None],
            [Some(Token::new(Device::Controller, pad)), None],
        ];
        SuppliedAction {
            spec: ActionSpec {
                id: id.into(),
                label_key: format!("bindings.action.{id}"),
                group_key: "bindings.group.test".into(),
                scope: Scope(scope),
                defaults: defaults.clone(),
                required: [true, true],
            },
            assigned: defaults,
        }
    }
    fn k(id: &str) -> Slot {
        Slot::new(id, Device::KeyboardMouse, Alternative::Primary)
    }
    fn key(code: &str) -> Token {
        Token::new(Device::KeyboardMouse, code)
    }
    #[test]
    fn safe_pair_swap_and_proposal() {
        let mut e = BindingEditor::from_snapshot(
            42,
            vec![
                row("shop", "KeyB", "Start", 3),
                row("map", "KeyM", "Back", 3),
            ],
        )
        .unwrap();
        e.begin_capture(k("map")).unwrap();
        let CaptureResult::Conflict(c) = e.offer(key("KeyB")).unwrap() else {
            panic!()
        };
        assert!(c.can_swap);
        assert!(!e.dirty());
        assert!(e.propose().is_err());
        e.swap().unwrap();
        assert_eq!(e.current(&k("map")).unwrap(), Some(&key("KeyB")));
        assert_eq!(e.current(&k("shop")).unwrap(), Some(&key("KeyM")));
        assert_eq!(e.propose().unwrap().based_on_revision, 42);
        assert_eq!(e.propose().unwrap().changes.len(), 2);
        e.discard();
        assert!(!e.dirty());
        assert_eq!(e.current(&k("map")).unwrap(), Some(&key("KeyM")));
    }
    #[test]
    fn disjoint_context_reuse_allowed() {
        let e = BindingEditor::from_snapshot(
            1,
            vec![
                row("jump", "Space", "South", 1),
                row("thaw", "Space", "South", 2),
            ],
        )
        .unwrap();
        assert!(e.duplicate_slots().is_empty());
        assert!(e.propose().is_ok());
    }
    #[test]
    fn multi_conflict_cannot_swap() {
        let mut e = BindingEditor::from_snapshot(
            1,
            vec![
                row("jump", "Space", "South", 1),
                row("thaw", "Space", "South", 2),
                row("map", "KeyM", "Back", 3),
            ],
        )
        .unwrap();
        e.begin_capture(k("map")).unwrap();
        let CaptureResult::Conflict(c) = e.offer(key("Space")).unwrap() else {
            panic!()
        };
        assert_eq!(c.others.len(), 2);
        assert!(!c.can_swap);
        assert!(e.swap().is_err());
        assert!(!e.dirty());
        e.abort_capture();
        assert!(e.propose().is_ok());
    }
    #[test]
    fn swap_that_creates_third_conflict_is_atomic() {
        let mut e = BindingEditor::from_snapshot(
            1,
            vec![
                row("jump", "Space", "South", 1),
                row("thaw", "KeyM", "West", 2),
                row("map", "KeyM", "Back", 1),
            ],
        )
        .unwrap();
        // Map (walk scope) takes Space from Jump. Old M goes to Jump -- this is legal
        // against Thaw (vehicle-only). For the reverse context geometry use broad target.
        e.begin_capture(k("jump")).unwrap();
        let CaptureResult::Conflict(c) = e.offer(key("KeyM")).unwrap() else {
            panic!()
        };
        assert!(c.can_swap);
        e.abort_capture();
        let mut e = BindingEditor::from_snapshot(
            1,
            vec![
                row("a", "KeyA", "South", 1),
                row("b", "KeyB", "West", 3),
                row("c", "KeyA", "East", 2),
            ],
        )
        .unwrap();
        e.begin_capture(k("a")).unwrap();
        let CaptureResult::Conflict(c) = e.offer(key("KeyB")).unwrap() else {
            panic!()
        };
        assert!(!c.can_swap);
        assert!(e.swap().is_err());
        assert!(!e.dirty());
    }
    #[test]
    fn device_switch_discards_pending_only_and_reset_is_scoped() {
        let mut e = BindingEditor::from_snapshot(
            1,
            vec![
                row("map", "KeyM", "Back", 3),
                row("shop", "KeyB", "Start", 3),
            ],
        )
        .unwrap();
        e.begin_capture(k("map")).unwrap();
        e.offer(key("KeyTab")).unwrap();
        e.begin_capture(k("shop")).unwrap();
        e.switch_device(Device::Controller);
        assert!(e.capture_slot().is_none());
        assert!(e.dirty());
        let p = Slot::new("map", Device::Controller, Alternative::Secondary);
        e.begin_capture(p.clone()).unwrap();
        assert_eq!(e.offer(key("KeyM")), Err(EditError::WrongDevice));
        e.offer(Token::new(Device::Controller, "DPadUp")).unwrap();
        assert_eq!(e.propose().unwrap().changes.len(), 2);
        e.reset_device().unwrap();
        assert!(e.current(&p).unwrap().is_none());
        assert_eq!(e.propose().unwrap().changes.len(), 1);
        e.discard();
        assert!(!e.dirty());
    }
    #[test]
    fn required_and_invalid_supplied_data() {
        let mut e = BindingEditor::from_snapshot(1, vec![row("map", "KeyM", "Back", 3)]).unwrap();
        assert_eq!(e.clear(&k("map")), Err(EditError::RequiredBinding));
        assert!(
            BindingEditor::from_snapshot(
                1,
                vec![
                    row("map", "KeyM", "Back", 3),
                    row("map", "KeyB", "Start", 1)
                ]
            )
            .is_err()
        );
        assert!(
            BindingEditor::from_snapshot(
                1,
                vec![
                    row("map", "KeyM", "Back", 3),
                    row("shop", "KeyM", "Start", 1)
                ]
            )
            .is_err()
        );
    }
}
