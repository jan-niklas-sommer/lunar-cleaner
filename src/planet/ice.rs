//! Einzige maßgebliche Eisfläche.
//! STUB – Umsetzung in E06, Signaturen stehen fest.

use super::{grid::PlanetGrid, patch::*};
use crate::session::types::*;
use bevy::{math::DVec3, prelude::*};

#[derive(Resource)]
pub struct IceWorld {
    _hexes: usize,
}

/// Seit dem letzten Abholen geänderte Bereiche, für die Darstellung.
#[derive(Default)]
pub struct DirtyIce {
    pub patches: Vec<PatchKey>,
    /// Felder mit geändertem Fortschritt (auch bei Abschluss)
    pub hexes: Vec<HexId>,
    /// Alles neu zeichnen (neue Runde oder Snapshot)
    pub all: bool,
}

#[allow(unused_variables)]
impl IceWorld {
    pub fn new(grid: &PlanetGrid, finish_percent: f64) -> Self {
        Self { _hexes: grid.len() }
    }
    /// Host: alle Treffer eines Ticks gemeinsam.
    pub fn apply(&mut self, grid: &PlanetGrid, hits: &[SurfaceHit]) -> Vec<ThawDelta> {
        Vec::new()
    }
    /// Gast: dieselben Treffer nachzeichnen, Fläche und Abschluss kommen aus `thaw`.
    pub fn replay(&mut self, grid: &PlanetGrid, hits: &[SurfaceHit], thaw: &[ThawDelta]) {}
    /// 0..=1, ungerundet
    pub fn progress(&self, hex: HexId) -> f64 {
        0.0
    }
    pub fn thawed_m2(&self, hex: HexId) -> f64 {
        0.0
    }
    pub fn is_complete(&self, hex: HexId) -> bool {
        false
    }
    pub fn completed_count(&self) -> u32 {
        0
    }
    pub fn all_complete(&self) -> bool {
        false
    }
    pub fn total_thawed_m2(&self) -> f64 {
        0.0
    }
    /// Freie Fläche durch gesamte Fläche, 0..=1
    pub fn total_progress(&self) -> f64 {
        0.0
    }
    pub fn is_ice(&self, grid: &PlanetGrid, dir: DVec3) -> bool {
        true
    }
    /// Noch vereiste Stellen eines Feldes, höchstens eine je Kachel von etwa
    /// `spacing_m`. Findet auch einzelne Restzellen. Einheitsvektoren.
    pub fn remaining_ice(&self, grid: &PlanetGrid, hex: HexId, spacing_m: f64) -> Vec<DVec3> {
        Vec::new()
    }
    /// Zustand einer Kachel für die Darstellung.
    pub fn patch(&self, key: PatchKey) -> PatchView<'_> {
        PatchView::Ice
    }
    /// Alle angetauten, nicht rein vereisten Kacheln eines offenen Feldes.
    pub fn touched_patches(&self, hex: HexId) -> Vec<PatchKey> {
        Vec::new()
    }
    pub fn take_dirty(&mut self) -> DirtyIce {
        DirtyIce::default()
    }
    pub fn encode(&self) -> Vec<u8> {
        Vec::new()
    }
    /// Ersetzt den Stand vollständig, setzt `DirtyIce::all`.
    pub fn decode(&mut self, grid: &PlanetGrid, data: &[u8]) -> Result<(), String> {
        Ok(())
    }
}

pub struct IcePlugin;

impl Plugin for IcePlugin {
    fn build(&self, _app: &mut App) {}
}
