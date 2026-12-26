//! Teilflächen: quadratische Kacheln in der flächentreuen Feldprojektion.

use crate::session::types::HexId;

/// Kantenlänge einer Zelle. Technische Auflösung, kein Spielwert.
pub const CELL_M: f64 = 0.025;
/// Zellen je Kachelkante
pub const PATCH_CELLS: usize = 64;
pub const PATCH_M: f64 = CELL_M * PATCH_CELLS as f64;

/// Kachel deckt in `PlanetGrid::to_local` [x, x+1) × [y, y+1) mal `PATCH_M` ab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PatchKey {
    pub hex: HexId,
    pub x: i16,
    pub y: i16,
}

/// Bit x der Zeile y: gesetzt = frei. Zellen außerhalb des Feldes sind 0.
pub type PatchBits = [u64; PATCH_CELLS];

pub enum PatchView<'a> {
    Ice,
    Free,
    Mixed(&'a PatchBits),
}
