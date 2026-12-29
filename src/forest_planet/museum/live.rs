//! Integration with the one confirmed E249 surface. A museum case can be
//! discarded at any time. It contains neither an entitlement nor save data.
use super::{Collection, FindId, Museum};
use crate::{
    global_coop_adapter::GuestFrostUpdate,
    thaw::{FrostSurface, ThawDelta},
};
use bevy::prelude::Resource;

#[derive(Resource)]
pub struct MuseumCase {
    pub(crate) catalog: Museum,
    pub(crate) book: Collection,
    pub(super) binding: Option<super::session::Binding>,
}

/// Replication updates presentation only. Even ChangedKeys can be part of a
/// multi-frame replay before ReplayComplete. Never emit a recovery or grant
/// from this path. Cancel local lifts on Detached or Replaced.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BookChange {
    Detached,
    Replaced,
    Updated,
    Unchanged,
}

impl MuseumCase {
    pub fn new(catalog: Museum, confirmed: &FrostSurface) -> Result<Self, String> {
        let book = catalog.project(confirmed)?;
        Ok(Self {
            catalog,
            book,
            binding: None,
        })
    }

    pub fn catalog(&self) -> &Museum {
        &self.catalog
    }

    pub fn confirmed(&self) -> Option<&Collection> {
        self.book.available().then_some(&self.book)
    }

    /// Synchronous Host/Solo observer after a successful pulse. The returned
    /// IDs are advisory for a local lift animation only, never a wallet input.
    pub fn observe(
        &mut self,
        after: &FrostSurface,
        delta: &ThawDelta,
    ) -> Result<Vec<FindId>, String> {
        match self.book.refresh(&self.catalog, after, delta) {
            Ok(finds) => Ok(finds),
            Err(error) => {
                self.book.entries.clear();
                Err(error)
            }
        }
    }

    /// Pass the current authenticated replica only. On world/catalogue change
    /// replace the entire MuseumCase. Use Full for initial join, role, binding
    /// or epoch changes, snapshot replacement, resync and sequence rollback.
    pub fn follow(
        &mut self,
        surface: Option<&FrostSurface>,
        update: &GuestFrostUpdate,
    ) -> Result<BookChange, String> {
        let Some(frost) = surface else {
            self.book.entries.clear();
            return Ok(BookChange::Detached);
        };
        if !self.catalog.accepts(frost) {
            self.book.entries.clear();
            return Err("museum frost profile mismatch".into());
        }
        if !self.book.available() || matches!(update, GuestFrostUpdate::Full) {
            self.book.entries.clear();
            self.book = self.catalog.project(frost)?;
            return Ok(BookChange::Replaced);
        }
        let GuestFrostUpdate::ChangedKeys(keys) = update else {
            return Ok(BookChange::Unchanged);
        };
        if let Err(e) = self
            .book
            .refresh_tiles(&self.catalog, frost, keys.iter().copied())
        {
            self.book.entries.clear();
            return Err(e);
        }
        Ok(BookChange::Updated)
    }

    /// Draw invalidation only. Two snapshots can have the same count but
    /// different stories. The catalogue budget is checked before generation.
    pub(super) fn displayed(&self) -> u128 {
        self.catalog
            .sites()
            .iter()
            .enumerate()
            .fold(0, |bits, (i, site)| {
                bits | (u128::from(self.book.contains(site.id)) << i)
            })
    }
}
