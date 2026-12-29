//! A read model of the confirmed ForestSurfaceV1 frost mask. The last real
//! heat action that releases the exhibit is the recovery action. There is
//! deliberately no "claim this ID" command, second journal, coin or save DTO.
//! Restore/join use project(); only live receipts may drive a lift animation.
pub mod book;
pub mod cover;
pub mod display;
pub mod live;
pub(crate) mod notes;
mod profile;
pub mod session;
pub mod vitrine;
#[cfg(test)]
use live::BookChange;
pub use live::MuseumCase;
mod sites;
pub use profile::{Family, MuseumProfile};

use crate::{
    layout::{ForestLayout, NodeId, VillageId},
    preview_streaming_mesh::LocalFrame,
    preview_world_support::NormalHomebasePlan,
    terrain::ForestTerrain,
    thaw::{
        FINE_FACE_RESOLUTION, FINE_FROST_VERSION, FULL_FROST, FrostCell, FrostSurface,
        FrostTileKey, ThawDelta,
    },
};
use bevy::math::DVec3;
use profile::MASK_SIDE;
use std::collections::{BTreeMap, BTreeSet};

/// Domain scoped by the caller's frozen forest world and catalogue key.
/// Slots are E199 family ordinals, not array offsets or runtime entity IDs.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct FindId {
    pub seed: u64,
    pub village: NodeId,
    pub family: Family,
    pub slot: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub id: FindId,
    pub village: VillageId,
    pub direction: DVec3,
    pub frame: LocalFrame,
    pub radius_m: f64,
    pub height_m: f64,
    /// Great-circle distance to the frozen home village anchor, not road length.
    pub home_distance_m: f64,
    pub home_district: bool,
    pub elevation_m: f64,
    pub moisture: f64,
    reserved_m: f64,
}

struct Footprint {
    // Relative areas in alpha-weighted texels on this model's tangent
    // plane. Several texels can share a cell; each contributes only once.
    cells: Vec<(FrostCell, u32)>,
    full: u64,
}

impl Footprint {
    fn build(site: &Site, raster: &FrostSurface, alpha: &[u8]) -> Result<Self, String> {
        let mut cells = BTreeMap::<FrostCell, u32>::new();
        // claude-cozy/discoveries/pruefen.py projects GLB +X, +Z onto
        // mask columns and rows. The local Ground transform is also the
        // render pose. No centre cell, screen-space proxy or depth estimate.
        let local = |i: usize| ((i as f64 + 0.5) * 2. / MASK_SIDE as f64 - 1.) * site.radius_m;
        for (i, &weight) in alpha.iter().enumerate().filter(|(_, w)| **w != 0) {
            let p = DVec3::new(local(i % MASK_SIDE), 0., local(i / MASK_SIDE));
            let cell = raster
                .cell_at(site.frame.local_to_body(p))
                .ok_or("invalid projected discovery footprint")?;
            *cells.entry(cell).or_default() += u32::from(weight);
        }
        let full = cells
            .values()
            .map(|&v| u64::from(v) * u64::from(FULL_FROST))
            .sum();
        if full == 0 {
            return Err("empty E200 discovery footprint".into());
        }
        Ok(Self {
            cells: cells.into_iter().collect(),
            full,
        })
    }

    fn observe(&self, frost: &FrostSurface, threshold: f64) -> Result<Exposure, String> {
        let mut ice = 0u64;
        for &(cell, weight) in &self.cells {
            ice +=
                u64::from(weight) * u64::from(frost.frost_cell(cell).ok_or("foreign frost cell")?);
        }
        let exposed = self.full - ice;
        Ok(Exposure {
            exposed,
            full: self.full,
            recovered: exposed as f64 * 100. >= self.full as f64 * threshold,
        })
    }
}

/// Pure identity for rejecting mismatched local assets/configuration in the
/// demo slot and handing off an exact catalogue to the world owner. This is
/// not a security or authentication token. Never changes the parent save ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CatalogueKey(u64);

impl CatalogueKey {
    fn bytes(&mut self, data: &[u8]) {
        for &byte in data {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    pub fn value(self) -> u64 {
        self.0
    }
    /// Only read from the world owner's already validated binding.
    pub fn from_value(value: u64) -> Self {
        Self(value)
    }
}

pub struct Museum {
    sites: Vec<Site>,
    footprints: Vec<Footprint>,
    by_tile: BTreeMap<FrostTileKey, Vec<usize>>,
    key: CatalogueKey,
    radius_m: f64,
    release_percent: f64,
}

impl Museum {
    pub fn generate(
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        settings: &MuseumProfile,
        base: Option<&NormalHomebasePlan>,
    ) -> Result<Self, String> {
        let sites = sites::generate(terrain, layout, settings, base)?;
        // Only the canonical mapper is used. It stays empty, no heat is applied
        // and no surface, tile or world is retained by the collection.
        let raster = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION)?;
        let edge = raster.tile_edge();
        let mut footprints = Vec::with_capacity(sites.len());
        let mut by_tile = BTreeMap::<FrostTileKey, Vec<usize>>::new();
        let mut key = CatalogueKey(0xcbf29ce484222325);
        key.bytes(b"ForestSurfaceV1/museum/1\0");
        key.bytes(&terrain.seed().to_le_bytes());
        key.bytes(&terrain.radius_m().to_le_bytes());
        key.bytes(&FINE_FACE_RESOLUTION.to_le_bytes());
        key.bytes(&settings.release_percent.to_le_bytes());
        for art in settings.families.values() {
            key.bytes(art.spec.family.key().as_bytes());
            key.bytes(&art.alpha);
        }
        for (i, site) in sites.iter().enumerate() {
            let art = &settings.families[&site.id.family];
            let footprint = Footprint::build(site, &raster, &art.alpha)?;
            for &(cell, _) in &footprint.cells {
                let indices = by_tile
                    .entry(FrostTileKey {
                        face: cell.face,
                        x: cell.x / edge,
                        y: cell.y / edge,
                    })
                    .or_default();
                if indices.last() != Some(&i) {
                    indices.push(i);
                }
            }
            key.bytes(site.id.family.key().as_bytes());
            key.bytes(&site.id.village.0.to_le_bytes());
            key.bytes(&site.id.slot.to_le_bytes());
            for p in [DVec3::ZERO, DVec3::X, DVec3::Y] {
                for value in site.frame.local_to_body(p).to_array() {
                    key.bytes(&value.to_le_bytes());
                }
            }
            key.bytes(&site.radius_m.to_le_bytes());
            key.bytes(&site.height_m.to_le_bytes());
            footprints.push(footprint);
        }
        Ok(Self {
            sites,
            footprints,
            by_tile,
            key,
            radius_m: terrain.radius_m(),
            release_percent: settings.release_percent,
        })
    }

    pub fn key(&self) -> CatalogueKey {
        self.key
    }
    pub fn sites(&self) -> &[Site] {
        &self.sites
    }
    pub fn threshold(&self) -> f64 {
        self.release_percent
    }

    /// The optional close-up's accessibility aid. Never a remote claim or
    /// authoritative contact. The host still checks reach and actual heat.
    pub(crate) fn remaining_cell(&self, frost: &FrostSurface, index: usize) -> Option<FrostCell> {
        if !self.accepts(frost) {
            return None;
        }
        self.footprints
            .get(index)?
            .cells
            .iter()
            .filter_map(|&(cell, weight)| {
                let score = weight * u32::from(frost.frost_cell(cell)?);
                (score > 0).then_some((score, cell))
            })
            .max_by_key(|&(score, _)| score)
            .map(|(_, cell)| cell)
    }

    fn accepts(&self, frost: &FrostSurface) -> bool {
        frost.face_resolution() == FINE_FACE_RESOLUTION && frost.radius_m() == self.radius_m
    }

    /// The caller has already checked world identity and catalogue selection.
    /// Full snapshots reseed presentation silently, including compact saves.
    pub fn project(&self, frost: &FrostSurface) -> Result<Collection, String> {
        if !self.accepts(frost) {
            return Err("museum frost profile mismatch".into());
        }
        let mut entries = BTreeMap::new();
        for (site, footprint) in self.sites.iter().zip(&self.footprints) {
            let state = footprint.observe(frost, self.release_percent)?;
            if entries.insert(site.id, state).is_some() {
                return Err("duplicate museum identity".into());
            }
        }
        Ok(Collection {
            key: self.key,
            entries,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Exposure {
    exposed: u64,
    full: u64,
    recovered: bool,
}

impl Exposure {
    pub fn fraction(self) -> f64 {
        self.exposed as f64 / self.full as f64
    }
    pub fn under_ice(self) -> bool {
        self.exposed == 0
    }
    pub fn recovered(self) -> bool {
        self.recovered
    }
}

/// A disposable projection. No gameplay or wallet writes. Even an untrusted
/// dirty-key hint can only trigger a read of already confirmed world cells.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Collection {
    key: CatalogueKey,
    entries: BTreeMap<FindId, Exposure>,
}

impl Collection {
    /// An empty projection is detached from the live session. A confirmed
    /// catalogue always contains at least one entry, even on a new globe.
    pub fn available(&self) -> bool {
        !self.entries.is_empty()
    }

    pub fn exposure(&self, id: FindId) -> Option<Exposure> {
        self.entries.get(&id).copied()
    }
    pub fn contains(&self, id: FindId) -> bool {
        self.exposure(id).is_some_and(Exposure::recovered)
    }
    pub fn recovered(&self) -> usize {
        self.entries.values().filter(|v| v.recovered).count()
    }
    pub fn total(&self) -> usize {
        self.entries.len()
    }
    pub fn counts(&self, family: Family) -> (usize, usize) {
        self.entries
            .iter()
            .filter(|(id, _)| id.family == family)
            .fold((0, 0), |(n, total), (_, v)| {
                (n + usize::from(v.recovered), total + 1)
            })
    }

    /// Hot path for the synchronous E249 observer, after the accepted pulse.
    /// Duplicate heat, a different actor on the same spot or replay of the
    /// same delta cannot produce a second transition for the same FindId.
    pub fn refresh(
        &mut self,
        catalog: &Museum,
        frost: &FrostSurface,
        delta: &ThawDelta,
    ) -> Result<Vec<FindId>, String> {
        if delta.version != FINE_FROST_VERSION
            || delta.face_resolution != FINE_FACE_RESOLUTION
            || delta.radius_m != catalog.radius_m
            || !delta.newly_thawed_m2.is_finite()
            || delta.newly_thawed_m2 < 0.
        {
            return Err("museum receipt profile mismatch".into());
        }
        self.refresh_tiles(catalog, frost, delta.changed_tiles.iter().map(|v| v.key))
    }

    /// Also accepts the native replica's confirmed ChangedKeys. Never derive
    /// a grant from a predicted aim, pending Guest command or partial BeforeTiles.
    pub fn refresh_tiles(
        &mut self,
        catalog: &Museum,
        frost: &FrostSurface,
        keys: impl IntoIterator<Item = FrostTileKey>,
    ) -> Result<Vec<FindId>, String> {
        if !self.available() || self.key != catalog.key || !catalog.accepts(frost) {
            return Err("museum collection/catalogue mismatch".into());
        }
        let mut dirty = BTreeSet::new();
        for key in keys {
            if let Some(sites) = catalog.by_tile.get(&key) {
                dirty.extend(sites.iter().copied());
            }
        }
        let mut changed = Vec::new();
        let mut added = Vec::new();
        for i in dirty {
            let id = catalog.sites[i].id;
            let old = self.entries.get(&id).ok_or("unknown discovery ID")?;
            let next = catalog.footprints[i].observe(frost, catalog.release_percent)?;
            if next.exposed < old.exposed {
                return Err("museum frost regression; require full validated snapshot".into());
            }
            if next.recovered && !old.recovered {
                added.push(id);
            }
            changed.push((id, next));
        }
        for (id, value) in changed {
            self.entries.insert(id, value);
        }
        Ok(added)
    }
}

#[cfg(test)]
mod pair_tests;
#[cfg(test)]
mod tests;
