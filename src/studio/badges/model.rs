//! E185 art-only gallery state; nothing awards, counts, persists or unlocks achievements.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Art {
    Breath,
    Crystal,
    Team,
    Fleet,
    Research,
    Orbit,
    Prestige,
}
impl Art {
    pub const ALL: [Self; 7] = [
        Self::Breath,
        Self::Crystal,
        Self::Team,
        Self::Fleet,
        Self::Research,
        Self::Orbit,
        Self::Prestige,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Breath => "breath",
            Self::Crystal => "crystal",
            Self::Team => "team",
            Self::Fleet => "fleet",
            Self::Research => "research",
            Self::Orbit => "orbit",
            Self::Prestige => "prestige",
        }
    }
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|art| art.key() == key)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum BadgeState {
    Locked,
    Started,
    Earned,
}
impl BadgeState {
    pub const ALL: [Self; 3] = [Self::Locked, Self::Started, Self::Earned];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::Started => "started",
            Self::Earned => "earned",
        }
    }
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.key() == key)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalText {
    pub de: String,
    pub en: String,
}
impl LocalText {
    pub fn new(de: &str, en: &str) -> Self {
        Self {
            de: de.into(),
            en: en.into(),
        }
    }
    pub fn valid(&self) -> bool {
        !self.de.trim().is_empty() && !self.en.trim().is_empty()
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Eligibility {
    Eligible,
    Disabled(LocalText),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub art: Art,
    pub state: BadgeState,
    /// Optional exact host-supplied criterion/progress text; never generated here.
    pub detail: Option<LocalText>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub revision: u64,
    pub entries: Vec<Entry>,
    pub eligibility: Eligibility,
}
impl Snapshot {
    pub fn validate(&self) -> Result<(), String> {
        if self.entries.is_empty() {
            return Err("empty art adapter snapshot".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for row in &self.entries {
            if !seen.insert(row.art) {
                return Err(format!("duplicate art ID {}", row.art.key()));
            }
            if row.detail.as_ref().is_some_and(|t| !t.valid()) {
                return Err("invalid supplied localized detail".into());
            }
        }
        if matches!(&self.eligibility,Eligibility::Disabled(t)if !t.valid()) {
            return Err("missing ineligible reason".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Gallery {
    snapshot: Snapshot,
    selected: Art,
}
impl Gallery {
    pub fn new(snapshot: Snapshot) -> Result<Self, String> {
        snapshot.validate()?;
        let selected = snapshot.entries[0].art;
        Ok(Self { snapshot, selected })
    }
    pub fn deliver(&mut self, snapshot: Snapshot) -> Result<(), String> {
        snapshot.validate()?;
        if !snapshot.entries.iter().any(|e| e.art == self.selected) {
            self.selected = snapshot.entries[0].art;
        }
        self.snapshot = snapshot;
        Ok(())
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
    pub fn selected(&self) -> Art {
        self.selected
    }
    pub fn select(&mut self, art: Art) -> bool {
        if self.snapshot.entries.iter().any(|e| e.art == art) {
            let changed = self.selected != art;
            self.selected = art;
            changed
        } else {
            false
        }
    }
    pub fn selected_entry(&self) -> &Entry {
        self.snapshot
            .entries
            .iter()
            .find(|e| e.art == self.selected)
            .expect("validated selection")
    }
    /// Historical earned art can remain visible; a disabled mode must not pretend
    /// an in-progress accomplishment is still accruing further progress.
    pub fn shown_state(&self, entry: &Entry) -> BadgeState {
        match (&self.snapshot.eligibility, entry.state) {
            (Eligibility::Disabled(_), BadgeState::Started) => BadgeState::Locked,
            _ => entry.state,
        }
    }
    pub fn visible_detail<'a>(&self, entry: &'a Entry) -> Option<&'a LocalText> {
        matches!(self.snapshot.eligibility, Eligibility::Eligible)
            .then_some(entry.detail.as_ref())
            .flatten()
    }
    pub fn unavailable(&self, entry: &Entry) -> bool {
        matches!(self.snapshot.eligibility, Eligibility::Disabled(_))
            && entry.state != BadgeState::Earned
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixtures() -> Snapshot {
        Snapshot {
            revision: 4,
            entries: Art::ALL
                .into_iter()
                .enumerate()
                .map(|(i, art)| Entry {
                    art,
                    state: BadgeState::ALL[i % 3],
                    detail: Some(LocalText::new("geliefert", "supplied")),
                })
                .collect(),
            eligibility: Eligibility::Eligible,
        }
    }
    #[test]
    fn selection_is_not_award() {
        let s = fixtures();
        let mut g = Gallery::new(s.clone()).unwrap();
        assert!(g.select(Art::Orbit));
        assert_eq!(g.snapshot(), &s);
        assert_eq!(g.selected_entry().art, Art::Orbit);
    }
    #[test]
    fn duplicate_or_blank_rejected_atomically() {
        let mut g = Gallery::new(fixtures()).unwrap();
        let orig = g.snapshot().clone();
        let mut s = orig.clone();
        s.entries.push(s.entries[0].clone());
        assert!(g.deliver(s).is_err());
        assert_eq!(g.snapshot(), &orig);
        let mut s = orig.clone();
        s.entries[0].detail = Some(LocalText::new(" ", "valid"));
        assert!(g.deliver(s).is_err());
        assert_eq!(g.snapshot(), &orig);
    }
    #[test]
    fn disabled_hides_progress_without_erasing_awards() {
        let mut s = fixtures();
        s.eligibility = Eligibility::Disabled(LocalText::new("Modus deaktiviert", "Mode disabled"));
        let g = Gallery::new(s.clone()).unwrap();
        for e in &s.entries {
            assert!(g.visible_detail(e).is_none());
            if e.state == BadgeState::Earned {
                assert_eq!(g.shown_state(e), BadgeState::Earned);
                assert!(!g.unavailable(e));
            } else {
                assert_eq!(g.shown_state(e), BadgeState::Locked);
                assert!(g.unavailable(e));
            }
        }
        assert_eq!(g.snapshot(), &s);
    }
    #[test]
    fn new_snapshot_does_not_infer_missing_art() {
        let mut g = Gallery::new(fixtures()).unwrap();
        g.select(Art::Orbit);
        let mut s = fixtures();
        s.entries.retain(|e| e.art != Art::Orbit);
        s.revision = 5;
        g.deliver(s.clone()).unwrap();
        assert_eq!(g.snapshot(), &s);
        assert_ne!(g.selected(), Art::Orbit);
        assert!(!g.select(Art::Orbit));
    }
    #[test]
    fn repeat_snapshot_is_idempotent() {
        let s = fixtures();
        let mut g = Gallery::new(s.clone()).unwrap();
        g.select(Art::Prestige);
        g.deliver(s.clone()).unwrap();
        assert_eq!(g.selected(), Art::Prestige);
        assert_eq!(g.snapshot(), &s);
    }
}
