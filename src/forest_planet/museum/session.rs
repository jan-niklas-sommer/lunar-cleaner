//! Optional E249 adapter. One disposable view, no new Bevy session resource,
//! checkpoint file, wire request, journal entry or source sequence.
use super::{
    CatalogueKey, Collection, FindId, Museum, MuseumCase, MuseumProfile, live::BookChange,
};
use crate::{
    global_coop_adapter::GuestFrostUpdate,
    global_save_adapter::global_save_profile,
    global_session_bridge::{GlobalSessionBridge, SessionFrameAuthority, SessionRole, SessionTick},
    layout::ForestLayout,
    preview_world_support::NormalHomebasePlan,
    save::ForestWorldIdentity,
    terrain::ForestTerrain,
};

/// Only the owner of a newly generated world may select a new catalogue.
/// Rejoin, restore and guest require its pinned expected identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogueSource {
    NewWorld,
    Frozen(CatalogueKey),
}

pub(super) struct Binding {
    role: SessionRole,
    world: ForestWorldIdentity,
}

#[derive(Debug, Eq, PartialEq)]
pub struct MuseumFrame {
    pub change: BookChange,
    /// Optional local presentation cues. Never an entitlement or a payout.
    pub lifts: Vec<FindId>,
}

impl MuseumFrame {
    fn silent(change: BookChange) -> Self {
        Self {
            change,
            lifts: Vec::new(),
        }
    }
}

impl MuseumCase {
    /// Call once per world, owner, session or profile switch. A guest without
    /// a validated Welcome starts detached. A loaded world never emits lifts.
    pub fn for_session(
        bridge: &GlobalSessionBridge,
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        settings: &MuseumProfile,
        home: Option<&NormalHomebasePlan>,
        source: CatalogueSource,
    ) -> Result<Self, String> {
        let role = bridge.role();
        let world = bridge.profile().identity();
        if bridge.fault().is_some()
            || (role == SessionRole::Guest && source == CatalogueSource::NewWorld)
            || global_save_profile(terrain, layout, world.nominal_frost_thickness_m)?.identity()
                != world
        {
            return Err("museum requires matching E249 session and world profile".into());
        }
        let catalog = Museum::generate(terrain, layout, settings, home)?;
        if let CatalogueSource::Frozen(key) = source
            && key != catalog.key()
        {
            return Err("incompatible frozen museum catalogue".into());
        }
        let book = if let Some(surface) = bridge.surface() {
            catalog.project(surface)?
        } else {
            Collection {
                key: catalog.key(),
                entries: Default::default(),
            }
        };
        Ok(Self {
            catalog,
            book,
            binding: Some(Binding {
                role,
                world: world.clone(),
            }),
        })
    }

    /// Pass None on a full history replacement or when the owner explicitly
    /// resynchronises an existing binding. Otherwise call once immediately
    /// after the real SessionTick. Read direct receipts only as dirtiness:
    /// the frame's final surface does not identify a finder or an exact pulse.
    pub fn sync(
        &mut self,
        bridge: &GlobalSessionBridge,
        tick: Option<&SessionTick>,
    ) -> Result<MuseumFrame, String> {
        let result = self.apply_session(bridge, tick);
        if result.is_err() {
            self.book.entries.clear();
        }
        result
    }

    fn apply_session(
        &mut self,
        bridge: &GlobalSessionBridge,
        tick: Option<&SessionTick>,
    ) -> Result<MuseumFrame, String> {
        let bound = self
            .binding
            .as_ref()
            .ok_or("museum was not bound with for_session")?;
        if bound.role != bridge.role()
            || &bound.world != bridge.profile().identity()
            || bridge.fault().is_some()
            || tick.is_some_and(|t| t.authority_fault.is_some())
        {
            return Err("stale or failed E249 museum binding".into());
        }
        let Some(tick) = tick else {
            return self
                .follow(bridge.surface(), &GuestFrostUpdate::Full)
                .map(MuseumFrame::silent);
        };
        match (&tick.authority, bound.role) {
            (SessionFrameAuthority::Guest { network, .. }, SessionRole::Guest) => {
                return self
                    .follow(bridge.surface(), &network.frost_update)
                    .map(MuseumFrame::silent);
            }
            (SessionFrameAuthority::Solo(_), SessionRole::Solo)
            | (SessionFrameAuthority::Host { .. }, SessionRole::Host) => {}
            _ => return Err("foreign authority in museum tick".into()),
        }
        let Some(frost) = bridge.surface().filter(|_| self.book.available()) else {
            return self
                .follow(bridge.surface(), &GuestFrostUpdate::Full)
                .map(MuseumFrame::silent);
        };
        let receipts = tick.confirmed_direct_receipts()?;
        if receipts.is_empty() {
            return Ok(MuseumFrame::silent(BookChange::Unchanged));
        }
        let keys = receipts
            .iter()
            .flat_map(|row| row.delta.changed_tiles.iter().map(|t| t.key));
        let lifts = self.book.refresh_tiles(&self.catalog, frost, keys)?;
        Ok(MuseumFrame {
            change: BookChange::Updated,
            lifts,
        })
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
