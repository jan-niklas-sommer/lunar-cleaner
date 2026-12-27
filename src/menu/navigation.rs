//! E237: the native menu route contract. These routes never launch or load a
//! world themselves: the session menu remains the only command producer.
use crate::save::ModeSlot;
use bevy::prelude::Resource;
use std::time::SystemTime;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomePage {
    #[default]
    Home,
    Solo,
    Coop,
    Host,
    Join,
    CreateSolo,
    CreateHost,
}
impl HomePage {
    pub const fn back(self) -> Option<Self> {
        Some(match self {
            Self::Home => return None,
            Self::Solo | Self::Coop => Self::Home,
            Self::Host | Self::Join => Self::Coop,
            Self::CreateSolo => Self::Solo,
            Self::CreateHost => Self::Host,
        })
    }
    pub const fn hosting(self) -> bool {
        matches!(self, Self::Host | Self::CreateHost)
    }
    pub const fn creates(self) -> bool {
        matches!(self, Self::CreateSolo | Self::CreateHost)
    }
}

/// The historical slot has no asserted mode; explicit slots have stable
/// names, but their saved mode identity is fully checked only on Load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldChoice {
    Legacy,
    Explicit(ModeSlot),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldEntry {
    pub slot: ModeSlot,
    pub modified: Option<SystemTime>,
    pub available: bool,
}

/// Optional verified save-side preview, not a reconstruction from a filename
/// or a guessed percentage. Bind each entry to its actual slot and file stamp.
/// No cache entry means no progress/name claim. Old saves remain readable.
#[derive(Clone, Debug, PartialEq)]
pub struct VerifiedWorldMetadata {
    pub slot: ModeSlot,
    pub modified: SystemTime,
    pub name: Option<String>,
    /// Verified 0..=10_000 fixed basis points; cannot carry NaN.
    pub freed_basis_points: Option<u16>,
}
#[derive(Default, Clone, Debug, PartialEq, Resource)]
pub struct WorldListMetadata(pub Vec<VerifiedWorldMetadata>);
impl WorldListMetadata {
    pub fn for_entry(&self, entry: &WorldEntry) -> Option<&VerifiedWorldMetadata> {
        entry.modified.and_then(|stamp| {
            self.0
                .iter()
                .find(|m| m.slot == entry.slot && m.modified == stamp && entry.available)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e237_preview_requires_exact_file_stamp_and_slot() {
        use crate::session::mode::{WorldId, WorldMode};
        let slot = ModeSlot {
            mode: WorldMode::Campaign,
            id: WorldId::checked([1; 16]).unwrap(),
            campaign_container: true,
        };
        let stamp = SystemTime::UNIX_EPOCH;
        let metadata = WorldListMetadata(vec![VerifiedWorldMetadata {
            slot,
            modified: stamp,
            name: Some("Verified".into()),
            freed_basis_points: Some(437),
        }]);
        let mut entry = WorldEntry {
            slot,
            modified: Some(stamp),
            available: true,
        };
        assert_eq!(
            metadata.for_entry(&entry).unwrap().freed_basis_points,
            Some(437)
        );
        entry.modified = Some(stamp + std::time::Duration::from_secs(1));
        assert!(metadata.for_entry(&entry).is_none());
        entry.modified = Some(stamp);
        entry.available = false;
        assert!(metadata.for_entry(&entry).is_none());
    }
    #[test]
    fn e237_every_page_has_one_parent_and_no_cycles() {
        use HomePage::*;
        let routes = [
            (Solo, Home),
            (Coop, Home),
            (Host, Coop),
            (Join, Coop),
            (CreateSolo, Solo),
            (CreateHost, Host),
        ];
        assert_eq!(Home.back(), None);
        for (page, parent) in routes {
            assert_eq!(page.back(), Some(parent));
            let mut cursor = Some(page);
            for _ in 0..4 {
                cursor = cursor.and_then(HomePage::back);
            }
            assert_eq!(cursor, None);
        }
        assert!(CreateHost.hosting() && CreateHost.creates());
        assert!(!CreateSolo.hosting() && CreateSolo.creates());
    }
}
