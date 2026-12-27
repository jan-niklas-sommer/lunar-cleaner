//! E97: host-authoritative volumes. No renderer/clock/transport dependence.
//! A legacy SurfaceHit is accompanied by its producer's immutable heat offer.

use super::{
    depth_store::{
        Baseline, Column, DepthCell, DepthError, DepthStore, MATERIAL_COUNT, PatchCheckpoint,
    },
    grid::PlanetGrid,
    ice::limit_masks,
    patch::{self, CELLS_PER_M2, Outline, PatchBits, PatchKey, Rows},
};
use crate::{
    balancing::strata::{MaterialId, ToolFamily, WorldProfile},
    session::types::{Cause, HexId, HitShape, SurfaceHit},
    tools::thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Effective heat numerator, in 10^-6 of an incident micro-SWE. This is the
/// fixed-point interpretation of E94's residual_heat_uj in Volume V1.
/// Never round each tiny pulse separately: even 0.1-efficiency pulses add up.
/// Crossing a material boundary consumes the last whole incident micro-SWE;
/// sub-micro rounding loss is reported, not magically converted to new heat.
pub const EFF_SCALE: u64 = 1_000_000;
const PERCENT_SCALE: u128 = 1_000_000; // parts per million of the field
const AREA_WEIGHT_SCALE: f64 = 1_000_000_000.0; // whole nano-m² for budget split
pub type MaterialAmounts = [u128; MATERIAL_COUNT];
type Masks = BTreeMap<PatchKey, Box<PatchBits>>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VolumeHit {
    pub surface: SurfaceHit,
    pub thermal: ThermalHit,
}

#[derive(Clone, Debug)]
pub struct ThermalRules {
    heat_per_m3: [f64; MATERIAL_COUNT],
    efficiency_q: [[u64; 7]; MATERIAL_COUNT],
}

#[derive(Clone, Debug)]
pub struct CellRules {
    cost_mm_q: [u64; MATERIAL_COUNT],
    efficiency_q: [[u64; 7]; MATERIAL_COUNT],
}

impl ThermalRules {
    pub fn from_profile(profile: &WorldProfile) -> Result<Self, String> {
        let mut out = Self {
            heat_per_m3: [0.0; MATERIAL_COUNT],
            efficiency_q: [[0; 7]; MATERIAL_COUNT],
        };
        for id in MaterialId::ALL {
            let material = profile.material(id);
            if !(material.waerme_pro_m3.is_finite() && material.waerme_pro_m3 > 0.0) {
                return Err(format!("{}.waerme_pro_m3: ungültig", id.key()));
            }
            out.heat_per_m3[id.index()] = material.waerme_pro_m3;
            for family in ToolFamily::ALL {
                let efficiency = material.efficiency(family);
                let q = (efficiency * EFF_SCALE as f64).round();
                if !(0.0..=1.0).contains(&efficiency) || (efficiency > 0.0 && q < 1.0) {
                    return Err(format!(
                        "{}.effizienz.{}: außerhalb des Wärmerasters",
                        id.key(),
                        family.key()
                    ));
                }
                out.efficiency_q[id.index()][family as usize] = q as u64;
            }
        }
        Ok(out)
    }

    /// One actual reference cell in a field. Same area for heat and payout.
    pub fn for_cell_area(&self, area_m2: f64) -> Result<CellRules, String> {
        let mut cost_mm_q = [0; MATERIAL_COUNT];
        for id in MaterialId::ALL {
            let q = (self.heat_per_m3[id.index()] * area_m2 / 1000.0
                * MICRO_HEAT_PER_UNIT as f64
                * EFF_SCALE as f64)
                .round();
            if !q.is_finite() || q < 1.0 || q >= u64::MAX as f64 {
                return Err(format!(
                    "{}.waerme_pro_m3: Zellkosten außerhalb des Wärmerasters",
                    id.key()
                ));
            }
            cost_mm_q[id.index()] = q as u64;
        }
        Ok(CellRules {
            cost_mm_q,
            efficiency_q: self.efficiency_q,
        })
    }
}

/// Incident units conserved exactly. Inefficient energy lost as heat does not
/// pay money; blocked/ground input never jumps to another cell or material.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeatAccounting {
    pub offered_uj: u128,
    pub applied_uj: u128,
    pub blocked_uj: u128,
    pub ground_uj: u128,
    pub boundary_rounding_q: u128,
}

impl HeatAccounting {
    fn add(&mut self, rhs: Self, n: u32) {
        let n = u128::from(n);
        self.offered_uj += n * rhs.offered_uj;
        self.applied_uj += n * rhs.applied_uj;
        self.blocked_uj += n * rhs.blocked_uj;
        self.ground_uj += n * rhs.ground_uj;
        self.boundary_rounding_q += n * rhs.boundary_rounding_q;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellMelt {
    pub next: DepthCell,
    pub energy: HeatAccounting,
}

/// Melt top to bottom. Credit only integer millimeters actually removed.
pub fn melt_cell(
    col: &Column,
    prior: DepthCell,
    family: ToolFamily,
    raw_uj: u64,
    rules: &CellRules,
) -> Result<CellMelt, DepthError> {
    let offered_uj = u128::from(raw_uj);
    let mut energy = HeatAccounting {
        offered_uj,
        ..Default::default()
    };
    if prior == DepthCell::FINISHED || col.total_depth_mm() == 0 {
        energy.ground_uj = offered_uj;
        return Ok(CellMelt {
            next: prior,
            energy,
        });
    }
    if prior.removed_mm >= col.total_depth_mm() {
        return Err(DepthError::Cell("Abtrag außerhalb der Säule"));
    }
    let mut remaining = col.total_depth_mm() - prior.removed_mm;
    let mut skipped = prior.removed_mm;
    let mut raw = offered_uj;
    let mut residual = u128::from(prior.residual_heat_uj);
    for layer in col.layers().iter().rev() {
        if skipped >= layer.depth_mm {
            skipped -= layer.depth_mm;
            continue;
        }
        let length = layer.depth_mm - skipped;
        skipped = 0;
        let material = usize::from(layer.material);
        let cost = u128::from(rules.cost_mm_q[material]);
        if residual >= cost {
            return Err(DepthError::Cell(
                "Wärmerest erreicht bereits einen Millimeter",
            ));
        }
        if raw == 0 {
            break;
        }
        let efficiency = u128::from(rules.efficiency_q[material][family as usize]);
        if efficiency == 0 {
            energy.blocked_uj += raw;
            raw = 0;
            break;
        }
        let required = cost * u128::from(length) - residual;
        let incident_needed = required.div_ceil(efficiency);
        if raw >= incident_needed {
            energy.applied_uj += incident_needed;
            raw -= incident_needed;
            energy.boundary_rounding_q += incident_needed * efficiency - required;
            remaining -= length;
            residual = 0;
        } else {
            energy.applied_uj += raw;
            let effective = residual + raw * efficiency;
            let removed = (effective / cost) as u32; // less than length
            remaining -= removed;
            residual = effective % cost;
            raw = 0;
            break;
        }
    }
    let next = if remaining == 0 {
        energy.ground_uj += raw;
        DepthCell::FINISHED
    } else {
        debug_assert_eq!(raw, 0);
        DepthCell {
            removed_mm: col.total_depth_mm() - remaining,
            residual_heat_uj: residual as u64,
        }
    };
    debug_assert_eq!(
        energy.offered_uj,
        energy.applied_uj + energy.blocked_uj + energy.ground_uj
    );
    Ok(CellMelt { next, energy })
}

/// The exact initial/rest mass of each contacted field. Persisted by E102.
/// No field ledger or raster rows are allocated for untouched worlds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldLedger {
    pub initial_mm_cells: MaterialAmounts,
    pub removed_mm_cells: MaterialAmounts,
    pub reference_cell_area_m2: f64,
    pub valid_count: u64,
    pub completed: bool,
}
impl FieldLedger {
    pub fn remaining(&self) -> MaterialAmounts {
        std::array::from_fn(|i| self.initial_mm_cells[i] - self.removed_mm_cells[i])
    }
    /// Reference-cell area is field-specific; never use the nominal raster area.
    pub fn removed_m3(&self) -> f64 {
        self.removed_mm_cells.iter().sum::<u128>() as f64 * self.reference_cell_area_m2 / 1000.0
    }
    pub fn fraction_removed(&self) -> f64 {
        let total: u128 = self.initial_mm_cells.iter().sum();
        if total == 0 {
            return 1.0;
        }
        self.removed_mm_cells.iter().sum::<u128>() as f64 / total as f64
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VolumeDelta {
    pub hex: HexId,
    pub cause: Cause,
    pub direct_mm_cells: MaterialAmounts,
    pub auto_mm_cells: MaterialAmounts,
    pub hex_removed_mm_cells: MaterialAmounts,
    pub initial_mm_cells: MaterialAmounts,
    pub reference_cell_area_m2: f64,
    pub completed: bool,
}

impl VolumeDelta {
    pub fn direct_m3(&self, material: MaterialId) -> f64 {
        self.direct_mm_cells[material.index()] as f64 * self.reference_cell_area_m2 / 1000.0
    }
    pub fn auto_m3(&self, material: MaterialId) -> f64 {
        self.auto_mm_cells[material.index()] as f64 * self.reference_cell_area_m2 / 1000.0
    }
}

/// Main-thread query at a stable reference-cell coordinate. E98 combines
/// remaining ice thickness with the matching independent relief bed height.
#[derive(Clone, Debug)]
pub struct SurfaceColumn {
    pub key: PatchKey,
    pub x: u8,
    pub y: u8,
    pub baseline: Column,
    pub cell: DepthCell,
}
impl SurfaceColumn {
    pub fn remaining_m(&self) -> f64 {
        f64::from(self.baseline.remaining_mm(self.cell)) / 1000.0
    }
    pub fn removed_m(&self) -> f64 {
        f64::from(self.baseline.total_depth_mm() - self.baseline.remaining_mm(self.cell)) / 1000.0
    }
    pub fn exposed(&self) -> Option<MaterialId> {
        let mut left = self.baseline.remaining_mm(self.cell);
        if left == 0 {
            return None;
        }
        for layer in self.baseline.layers() {
            if left <= layer.depth_mm {
                return MaterialId::try_from(layer.material).ok();
            }
            left -= layer.depth_mm;
        }
        None
    }
}

/// Bounded presentation metadata sampled from a cell that really lost this
/// material in the checked transaction. No residual/auto-completion events.
pub const MAX_VOLUME_CONTACT_SAMPLES: usize = 24;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeContactSample {
    pub cause: Cause,
    pub material: MaterialId,
    pub key: PatchKey,
    pub direction: DVec3,
    /// Exact material mass lost in the representative patch selection.
    pub patch_direct_m3: f64,
}

#[derive(Default, Debug)]
pub struct ExcavationReport {
    pub deltas: Vec<VolumeDelta>,
    pub heat: BTreeMap<Cause, HeatAccounting>,
    pub contacts: Vec<VolumeContactSample>,
}

fn record_contact(contacts: &mut Vec<VolumeContactSample>, sample: VolumeContactSample) {
    // At most one strongest actual representative per cause/material;
    // capped globally with deterministic tie order from the edit loop.
    if let Some(old) = contacts
        .iter_mut()
        .find(|c| c.cause == sample.cause && c.material == sample.material)
    {
        if sample.patch_direct_m3 > old.patch_direct_m3 {
            *old = sample;
        }
        return;
    }
    if contacts.len() < MAX_VOLUME_CONTACT_SAMPLES {
        contacts.push(sample);
        return;
    }
    if let Some((idx, smallest)) = contacts
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.patch_direct_m3.total_cmp(&b.1.patch_direct_m3))
    {
        if sample.patch_direct_m3 > smallest.patch_direct_m3 {
            contacts[idx] = sample;
        }
    }
}

/// Shared derived presentation statistics, not an additional mass/economy ledger.
/// The exact persisted material counts and per-field areas remain authoritative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExcavationStatistics {
    pub removed_m3: f64,
    pub field_progress_sum: f64,
    pub completed_count: usize,
}
impl ExcavationStatistics {
    fn from_ledger(field: &FieldLedger) -> Self {
        Self {
            removed_m3: field.removed_m3(),
            field_progress_sum: field.fraction_removed(),
            completed_count: field.completed as usize,
        }
    }
    fn combine(self, rhs: Self) -> Self {
        Self {
            removed_m3: self.removed_m3 + rhs.removed_m3,
            field_progress_sum: self.field_progress_sum + rhs.field_progress_sum,
            completed_count: self.completed_count + rhs.completed_count,
        }
    }
}

/// Sparse fixed-key aggregate tree (one path of u32::BITS per changed field).
/// Recombine left then right from absolute child state, never accumulate
/// new-minus-old floating differences. This avoids drift on repeated edits,
/// and produces identical bits for identical field ledgers regardless of
/// whether reached through host hits, absolute deltas, or save/snapshot.
/// Only nonzero contributions allocate nodes; an untouched round is empty.
#[derive(Default)]
struct StatisticsNode {
    total: ExcavationStatistics,
    children: [Option<Box<StatisticsNode>>; 2],
}
impl StatisticsNode {
    fn value(node: &Option<Box<Self>>) -> ExcavationStatistics {
        node.as_ref()
            .map_or_else(ExcavationStatistics::default, |n| n.total)
    }
    fn set(node: &mut Option<Box<Self>>, key: u32, bits: u32, total: ExcavationStatistics) {
        if node.is_none() && total == ExcavationStatistics::default() {
            return;
        }
        let current = node.get_or_insert_with(Default::default);
        if bits == 0 {
            current.total = total;
        } else {
            let branch = ((key >> (bits - 1)) & 1) as usize;
            Self::set(&mut current.children[branch], key, bits - 1, total);
            current.total =
                Self::value(&current.children[0]).combine(Self::value(&current.children[1]));
        }
        if current.total == ExcavationStatistics::default() {
            *node = None;
        }
    }
}

pub struct ExcavationWorld {
    depth: DepthStore,
    fields: BTreeMap<HexId, FieldLedger>,
    statistics: Option<Box<StatisticsNode>>,
    raster_cache: BTreeMap<HexId, Rows>,
    finish_ppm: u128,
    // Optional bounded, derived R9 presentation/contact cache. Never a
    // stored/rewarded ice volume and never included in save or network state.
    edit_shoulder_cache: std::sync::Mutex<super::smooth_edit::EditShoulderCache>,
}

#[derive(Default)]
struct TickCheckpoint {
    patches: BTreeMap<PatchKey, PatchCheckpoint>,
    fields: BTreeMap<HexId, Option<FieldLedger>>,
}
#[must_use = "complete the sparse replica transaction with commit or rollback"]
pub(crate) struct ReplicaCheckpoint(TickCheckpoint);
impl TickCheckpoint {
    fn field(&mut self, world: &ExcavationWorld, hex: HexId) {
        self.fields
            .entry(hex)
            .or_insert_with(|| world.fields.get(&hex).cloned());
    }
    fn patch(&mut self, world: &ExcavationWorld, key: PatchKey) {
        self.patches
            .entry(key)
            .or_insert_with(|| world.depth.checkpoint_patch(key));
    }
    fn commit(self, world: &mut ExcavationWorld) {
        // Every possible ledger insertion/change was checkpointed before
        // mutation. Publish one absolute contribution per changed field,
        // only after the complete transaction (including E101) accepted.
        for (hex, before) in self.fields {
            let after = world.fields.get(&hex);
            if before.as_ref() != after {
                let total = after.map_or_else(
                    ExcavationStatistics::default,
                    ExcavationStatistics::from_ledger,
                );
                StatisticsNode::set(&mut world.statistics, hex.0, u32::BITS, total);
            }
        }
    }
    fn restore(self, world: &mut ExcavationWorld) {
        // Derived statistics have not been touched during the transaction.
        for (_, checkpoint) in self.patches {
            world.depth.restore_patch(checkpoint);
        }
        for (hex, ledger) in self.fields {
            if let Some(ledger) = ledger {
                world.fields.insert(hex, ledger);
            } else {
                world.fields.remove(&hex);
            }
        }
    }
}

fn plus(dst: &mut MaterialAmounts, src: MaterialAmounts) {
    for (a, b) in dst.iter_mut().zip(src) {
        *a += b;
    }
}

impl ExcavationWorld {
    pub fn new(finish_percent: f64) -> Result<Self, String> {
        let ppm = (finish_percent / 100.0 * PERCENT_SCALE as f64).round();
        if !ppm.is_finite() || ppm < 1.0 || ppm > PERCENT_SCALE as f64 {
            return Err("abschluss_prozent außerhalb des Volumenrasters".into());
        }
        Ok(Self {
            depth: DepthStore::new(),
            fields: BTreeMap::new(),
            statistics: None,
            raster_cache: BTreeMap::new(),
            finish_ppm: ppm as u128,
            edit_shoulder_cache: std::sync::Mutex::new(super::smooth_edit::EditShoulderCache::default()),
        })
    }

    pub(crate) fn edit_shoulder_cache(&self) -> &std::sync::Mutex<super::smooth_edit::EditShoulderCache> {
        &self.edit_shoulder_cache
    }
    pub fn depth(&self) -> &DepthStore {
        &self.depth
    }
    pub fn depth_mut(&mut self) -> &mut DepthStore {
        &mut self.depth
    }
    pub fn field(&self, hex: HexId) -> Option<&FieldLedger> {
        self.fields.get(&hex)
    }
    pub fn field_ledgers(&self) -> impl Iterator<Item = (HexId, &FieldLedger)> {
        self.fields.iter().map(|(hex, ledger)| (*hex, ledger))
    }
    pub fn is_complete(&self, hex: HexId) -> bool {
        self.fields.get(&hex).is_some_and(|field| field.completed)
    }

    pub fn progress(&self, hex: HexId) -> f64 {
        self.field(hex).map_or(0.0, FieldLedger::fraction_removed)
    }
    pub fn statistics(&self) -> ExcavationStatistics {
        StatisticsNode::value(&self.statistics)
    }
    pub fn completed_count(&self) -> usize {
        self.statistics().completed_count
    }

    /// Convert a unit direction to the authoritative reference cell. At a
    /// field boundary, choose the nearest valid center from that field rather
    /// than accidentally query a clipped, never-editable outside cell.
    pub fn sample_at(
        &self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        direction: DVec3,
    ) -> Result<SurfaceColumn, String> {
        if !direction.is_finite() || direction.length_squared() < 1e-20 {
            return Err("ungültige Oberflächenrichtung".into());
        }
        let direction = direction.normalize();
        let hex = grid.hex_at(direction);
        let point = grid.to_local(hex, direction);
        let base = (point / patch::CELL_M).floor();
        let (cx, cy) = (base.x as i32, base.y as i32);
        let inside =
            |x: i32, y: i32| grid.hex_at(grid.from_local(hex, patch::cell_center(x, y))) == hex;
        let (gx, gy) = if inside(cx, cy) {
            (cx, cy)
        } else {
            (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (cx + dx, cy + dy)))
                .filter(|&(x, y)| inside(x, y))
                .min_by(|&(ax, ay), &(bx, by)| {
                    patch::cell_center(ax, ay)
                        .distance_squared(point)
                        .total_cmp(&patch::cell_center(bx, by).distance_squared(point))
                        .then_with(|| (ax, ay).cmp(&(bx, by)))
                })
                .ok_or("keine gültige Oberflächenzelle am Feldrand")?
        };
        let key = PatchKey {
            hex,
            x: i16::try_from(gx.div_euclid(64)).map_err(|_| "Tiefenkoordinate außerhalb Raster")?,
            y: i16::try_from(gy.div_euclid(64)).map_err(|_| "Tiefenkoordinate außerhalb Raster")?,
        };
        let (x, y) = (gx.rem_euclid(64) as u8, gy.rem_euclid(64) as u8);
        let (column, cell) = if self.is_complete(hex) {
            (baseline.column(key, x, y), DepthCell::FINISHED)
        } else {
            self.depth
                .sample_column(key, x, y, baseline)
                .map_err(|e| e.to_string())?
        };
        Ok(SurfaceColumn {
            key,
            x,
            y,
            baseline: column,
            cell,
        })
    }

    /// Remaining radial ice above the bed, in meters; no visual LOD.
    pub fn depth_at(
        &self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        direction: DVec3,
    ) -> Result<f64, String> {
        Ok(self.sample_at(grid, baseline, direction)?.remaining_m())
    }
    pub fn exposed_at(
        &self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        direction: DVec3,
    ) -> Result<Option<MaterialId>, String> {
        Ok(self.sample_at(grid, baseline, direction)?.exposed())
    }

    pub fn valid_mask(grid: &PlanetGrid, key: PatchKey) -> Result<PatchBits, String> {
        if key.hex.0 as usize >= grid.len() {
            return Err("ungültiger Tiefenkachelschlüssel".into());
        }
        let mask = Rows::of_hex(grid, key.hex).mask(key.x, key.y);
        if patch::count(&mask) == 0 {
            return Err("Tiefenkachel liegt außerhalb des Feldes".into());
        }
        Ok(mask)
    }

    fn raster(&mut self, grid: &PlanetGrid, hex: HexId) -> &Rows {
        // Only a bounded cache of row spans, never a world-sized raster.
        const CACHED_FIELDS: usize = 64;
        if !self.raster_cache.contains_key(&hex) && self.raster_cache.len() >= CACHED_FIELDS {
            self.raster_cache.pop_first();
        }
        self.raster_cache
            .entry(hex)
            .or_insert_with(|| Rows::of_hex(grid, hex))
    }

    fn initial_field(
        grid: &PlanetGrid,
        hex: HexId,
        rows: &Rows,
        baseline: &impl Baseline,
    ) -> Result<FieldLedger, DepthError> {
        let count = rows.cells();
        if count == 0 {
            return Err(DepthError::Coordinates);
        }
        if let Some((cells, initial)) = baseline.initial_field_totals(hex) {
            if cells != count {
                return Err(DepthError::Column(
                    "Generator-Feldsumme deckt falsche Rasterzellen ab",
                ));
            }
            let maximum = u128::from(count) * u128::from(u32::MAX - 1);
            let sum = initial.iter().try_fold(0u128, |acc, &v| acc.checked_add(v));
            if sum.is_none_or(|sum| sum > maximum) {
                return Err(DepthError::Column(
                    "Generator-Feldsumme überschreitet das Tiefenraster",
                ));
            }
            return Ok(FieldLedger {
                initial_mm_cells: initial,
                removed_mm_cells: [0; MATERIAL_COUNT],
                reference_cell_area_m2: grid.area_m2(hex) / count as f64,
                valid_count: count,
                completed: false,
            });
        }
        let mut initial = [0; MATERIAL_COUNT];
        let empty = DepthStore::new();
        let mut result = Ok(());
        rows.for_each_patch(None, |x, y, mask| {
            if result.is_err() {
                return;
            }
            match empty.measure_mask(PatchKey { hex, x, y }, mask, baseline) {
                Ok(sum) => plus(&mut initial, sum.initial_mm_cells),
                Err(err) => result = Err(err),
            }
        });
        result?;
        Ok(FieldLedger {
            initial_mm_cells: initial,
            removed_mm_cells: [0; MATERIAL_COUNT],
            reference_cell_area_m2: grid.area_m2(hex) / count as f64,
            valid_count: count,
            completed: false,
        })
    }

    fn ensure_field(
        &mut self,
        grid: &PlanetGrid,
        hex: HexId,
        baseline: &impl Baseline,
    ) -> Result<(), DepthError> {
        if !self.fields.contains_key(&hex) {
            let rows = self.raster(grid, hex);
            let ledger = Self::initial_field(grid, hex, rows, baseline)?;
            self.fields.insert(hex, ledger);
        }
        Ok(())
    }

    fn masks(&mut self, grid: &PlanetGrid, hit: VolumeHit) -> Masks {
        let shape = match hit.surface.shape {
            HitShape::Disc { center, radius_m } => Outline::disc(center, radius_m, grid.radius()),
            HitShape::Lane { from, to, width_m } => {
                Outline::band(from, to, width_m, width_m, grid.radius())
            }
            HitShape::Cone {
                apex,
                to,
                end_width_m,
            } => Outline::band(apex, to, 0.0, end_width_m, grid.radius()),
        };
        let Some(shape) = shape else {
            return Masks::new();
        };
        let mut masks = Masks::new();
        for hex in shape.hexes(grid) {
            let rows = self.raster(grid, hex);
            for piece in shape.raster(grid, hex, rows) {
                piece.for_each_patch(None, |x, y, mask| {
                    let old = masks
                        .entry(PatchKey { hex, x, y })
                        .or_insert_with(|| Box::new(patch::EMPTY));
                    for (dst, src) in old.iter_mut().zip(mask) {
                        *dst |= *src;
                    }
                });
            }
        }
        // Breath deliberately pads its radius for lattice alignment. Restrict
        // to the nearest fixed footprint cells exactly once, not nearest
        // unfinished cells. Other tools use their whole geometry; thermal
        // power replaces the legacy cap on newly cleared square meters.
        if hit.thermal.family == ToolFamily::Breath {
            if let Some(area) = hit.surface.max_area_m2 {
                let limit = if area.is_finite() && area > 0.0 {
                    (area * CELLS_PER_M2).floor() as u64
                } else {
                    0
                };
                limit_masks(&mut masks, limit, grid, shape.origin);
            }
        }
        masks.retain(|_, bits| patch::count(bits) != 0);
        masks
    }

    /// E102 staging: after installing validated depth payloads, verify the
    /// persisted ledger against generated starting mass and real stored cuts.
    /// No retroactive bonuses or reconstruction of unknown completed fields.
    pub fn install_field_ledger(
        &mut self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        hex: HexId,
        ledger: FieldLedger,
    ) -> Result<(), String> {
        if hex.0 as usize >= grid.len() || self.fields.contains_key(&hex) {
            return Err("ungültiger/doppelter Volumenfeldschlüssel".into());
        }
        let rows = Rows::of_hex(grid, hex);
        let initial = Self::initial_field(grid, hex, &rows, baseline).map_err(|e| e.to_string())?;
        if initial.initial_mm_cells != ledger.initial_mm_cells
            || initial.valid_count != ledger.valid_count
            || initial.reference_cell_area_m2.to_bits() != ledger.reference_cell_area_m2.to_bits()
        {
            return Err("Volumenfeld passt nicht zum Generatorprofil/Raster".into());
        }
        let mut measured = [0; MATERIAL_COUNT];
        for key in self.depth.changed_keys_in_hex(hex) {
            if ledger.completed {
                return Err("abgeschlossenes Feld enthält Tiefendetails".into());
            }
            let valid = rows.mask(key.x, key.y);
            DepthStore::validate_patch(key, &self.depth.snapshot_patch(key), &valid, baseline)
                .map_err(|e| e.to_string())?;
            let sum = self
                .depth
                .measure_mask(key, &valid, baseline)
                .map_err(|e| e.to_string())?;
            plus(
                &mut measured,
                std::array::from_fn(|i| sum.initial_mm_cells[i] - sum.remaining_mm_cells[i]),
            );
        }
        if ledger.completed {
            measured = ledger.initial_mm_cells;
        }
        if measured != ledger.removed_mm_cells {
            return Err("Volumenfeldbilanz passt nicht zu Tiefenkacheln".into());
        }
        if !ledger.completed
            && ledger.removed_mm_cells.iter().sum::<u128>() * PERCENT_SCALE
                >= ledger.initial_mm_cells.iter().sum::<u128>() * self.finish_ppm
            && ledger.initial_mm_cells.iter().any(|&v| v > 0)
        {
            return Err("nicht abgeschlossener Feldstand überschreitet Abschlussschwelle".into());
        }
        // V4/local load/guest snapshot construct a detached ExcavationWorld.
        // The same absolute leaf is reconstructed from each validated ledger;
        // no cache data is serialized, trusted from the wire, or paid again.
        let total = ExcavationStatistics::from_ledger(&ledger);
        self.fields.insert(hex, ledger);
        StatisticsNode::set(&mut self.statistics, hex.0, u32::BITS, total);
        Ok(())
    }

    /// Final staging check: no orphan changed patch; residual is smaller
    /// than one mm of currently exposed material under the frozen rules.
    pub fn validate_restored(
        &self,
        baseline: &impl Baseline,
        rules: &ThermalRules,
    ) -> Result<(), String> {
        for key in self.depth.changed_keys() {
            let field = self
                .fields
                .get(&key.hex)
                .ok_or("Tiefenkachel ohne Feldbilanz")?;
            if field.completed {
                return Err("Tiefenkachel in abgeschlossenem Feld".into());
            }
            let cell_rules = rules.for_cell_area(field.reference_cell_area_m2)?;
            let mut error = None;
            self.depth.visit_changed_regions(key, |region, cell| {
                if error.is_none() {
                    if let Err(e) = validate_heat_region(key, region, cell, baseline, &cell_rules) {
                        error = Some(e);
                    }
                }
            });
            if let Some(error) = error {
                return Err(error.to_string());
            }
        }
        Ok(())
    }

    /// Atomic guest-side absolute update after wire sequence, digest, and
    /// other frame blobs were validated by E103. Every changed tile has its
    /// authoritative field ledger in this batch (including heat-only tiles).
    /// Verify only touched patches against the prior exact ledger. Completion
    /// is an explicit host marker: all old details for that field disappear,
    /// even if the frame omitted individual redundant tombstones.
    /// No guest edits/dirty messages or payout callbacks.
    pub fn install_replica_update(
        &mut self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        rules: &ThermalRules,
        tiles: &[(PatchKey, Vec<u8>)],
        ledgers: &[(HexId, FieldLedger)],
    ) -> Result<(), String> {
        let staged = self.stage_replica_update(grid, baseline, rules, tiles, ledgers)?;
        self.commit_replica_update(staged);
        Ok(())
    }
    /// Keep the existing sparse undo journal while the network adapter checks
    /// independent metadata against actual candidate depth. Caller MUST either
    /// commit or rollback before leaving the same exclusive transaction.
    pub(crate) fn stage_replica_update(
        &mut self, grid:&PlanetGrid, baseline:&impl Baseline, rules:&ThermalRules,
        tiles:&[(PatchKey,Vec<u8>)], ledgers:&[(HexId,FieldLedger)]
    ) -> Result<ReplicaCheckpoint,String> {
        let mut checkpoint=TickCheckpoint::default();
        if let Err(e)=self.install_replica_inner(grid,baseline,rules,tiles,ledgers,&mut checkpoint){
            checkpoint.restore(self); return Err(e);
        }
        Ok(ReplicaCheckpoint(checkpoint))
    }
    pub(crate) fn commit_replica_update(&mut self, staged:ReplicaCheckpoint) { staged.0.commit(self); }
    pub(crate) fn rollback_replica_update(&mut self, staged:ReplicaCheckpoint) { staged.0.restore(self); }

    fn install_replica_inner(
        &mut self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        rules: &ThermalRules,
        tiles: &[(PatchKey, Vec<u8>)],
        ledgers: &[(HexId, FieldLedger)],
        checkpoint: &mut TickCheckpoint,
    ) -> Result<(), String> {
        let mut incoming = BTreeMap::new();
        let mut measured = BTreeMap::new();
        for (hex, ledger) in ledgers {
            if hex.0 as usize >= grid.len() || incoming.insert(*hex, ledger).is_some() {
                return Err("ungültiger/doppelter Volumenfeldschlüssel im Delta".into());
            }
            checkpoint.field(self, *hex);
            self.ensure_field(grid, *hex, baseline)
                .map_err(|e| e.to_string())?;
            let old = &self.fields[hex];
            if old.initial_mm_cells != ledger.initial_mm_cells
                || old.valid_count != ledger.valid_count
                || old.reference_cell_area_m2.to_bits() != ledger.reference_cell_area_m2.to_bits()
                || (old.completed && old != ledger)
                || ledger
                    .removed_mm_cells
                    .iter()
                    .zip(ledger.initial_mm_cells)
                    .any(|(&n, max)| n > max)
            {
                return Err("Volumenfeld-Delta passt nicht zur gültigen Baseline".into());
            }
            if ledger.completed {
                if ledger.removed_mm_cells != ledger.initial_mm_cells {
                    return Err("abgeschlossenes Volumenfeld nicht vollständig bilanziert".into());
                }
            } else {
                let initial: u128 = ledger.initial_mm_cells.iter().sum();
                let removed: u128 = ledger.removed_mm_cells.iter().sum();
                if initial != 0 && removed * PERCENT_SCALE >= initial * self.finish_ppm {
                    return Err("Volumenfeld-Delta fehlt Abschlussmarker".into());
                }
            }
            measured.insert(*hex, old.removed_mm_cells);
        }
        let mut seen = std::collections::BTreeSet::new();
        for (key, bytes) in tiles {
            let ledger = incoming
                .get(&key.hex)
                .ok_or("Tiefenkachel-Delta ohne Feldbilanz")?;
            if !seen.insert(*key) {
                return Err("doppelte Tiefenkachel im Delta".into());
            }
            let valid = self.raster(grid, key.hex).mask(key.x, key.y);
            if patch::count(&valid) == 0 {
                return Err("Tiefenkachel-Delta außerhalb des Feldes".into());
            }
            DepthStore::validate_patch(*key, bytes, &valid, baseline).map_err(|e| e.to_string())?;
            if ledger.completed && bytes.as_slice() != [super::depth_store::PATCH_FORMAT, 0] {
                return Err("Tiefendetails im abgeschlossenen Delta-Feld".into());
            }
            checkpoint.patch(self, *key);
            if ledger.completed {
                self.depth
                    .install_patch(*key, bytes)
                    .map_err(|e| e.to_string())?;
                continue;
            }
            let before = self
                .depth
                .measure_mask(*key, &valid, baseline)
                .map_err(|e| e.to_string())?;
            self.depth
                .install_patch(*key, bytes)
                .map_err(|e| e.to_string())?;
            let after = self
                .depth
                .measure_mask(*key, &valid, baseline)
                .map_err(|e| e.to_string())?;
            let cell_rules = rules.for_cell_area(ledger.reference_cell_area_m2)?;
            let mut error = None;
            self.depth.visit_changed_regions(*key, |region, cell| {
                if error.is_none() {
                    if let Err(e) = validate_heat_region(*key, region, cell, baseline, &cell_rules)
                    {
                        error = Some(e);
                    }
                }
            });
            if let Some(e) = error {
                return Err(e.to_string());
            }
            let tally = measured.get_mut(&key.hex).unwrap();
            for i in 0..MATERIAL_COUNT {
                let delta = before.remaining_mm_cells[i]
                    .checked_sub(after.remaining_mm_cells[i])
                    .ok_or("Tiefenkachel-Delta fügt Eis hinzu")?;
                tally[i] = tally[i]
                    .checked_add(delta)
                    .ok_or("Volumen-Delta überläuft Materialbilanz")?;
            }
        }
        for (&hex, ledger) in &incoming {
            if ledger.completed {
                let keys: Vec<_> = self.depth.changed_keys_in_hex(hex).collect();
                for key in keys {
                    checkpoint.patch(self, key);
                    self.depth
                        .install_patch(key, &[super::depth_store::PATCH_FORMAT, 0])
                        .map_err(|e| e.to_string())?;
                }
            } else if measured[&hex] != ledger.removed_mm_cells {
                return Err(
                    "Volumenfeld-Delta stimmt nicht mit Tiefenkachel-Deltas überein".into(),
                );
            }
            self.fields.insert(hex, (**ledger).clone());
        }
        Ok(())
    }

    /// Apply confirmed hit sequence exactly once. Completion after the last
    /// hit of the tick, even if an earlier hit crosses the threshold.
    pub fn apply(
        &mut self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        rules: &ThermalRules,
        hits: &[VolumeHit],
    ) -> Result<ExcavationReport, String> {
        self.apply_checked(grid, baseline, rules, hits, |_| Ok(()))
    }

    /// Keep the sparse undo checkpoint alive until another authoritative
    /// atomic subsystem (E101 account booking) has accepted the final report.
    /// Callback must not leave external partial side effects on Err.
    pub fn apply_checked(
        &mut self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        rules: &ThermalRules,
        hits: &[VolumeHit],
        validate: impl FnOnce(&ExcavationReport) -> Result<(), String>,
    ) -> Result<ExcavationReport, String> {
        let mut checkpoint = TickCheckpoint::default();
        let result = self
            .apply_inner(grid, baseline, rules, hits, &mut checkpoint)
            .and_then(|report| {
                validate(&report)?;
                Ok(report)
            });
        if result.is_err() {
            checkpoint.restore(self);
        } else {
            checkpoint.commit(self);
        }
        result
    }

    fn apply_inner(
        &mut self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        rules: &ThermalRules,
        hits: &[VolumeHit],
        checkpoint: &mut TickCheckpoint,
    ) -> Result<ExcavationReport, String> {
        let mut report = ExcavationReport::default();
        let mut direct: BTreeMap<(HexId, Cause), MaterialAmounts> = BTreeMap::new();
        let mut last_cause = BTreeMap::new();
        for &hit in hits {
            let cause = hit.surface.cause;
            let masks = self.masks(grid, hit);
            let budget = u128::from(hit.thermal.energy_uj);
            let energy = report.heat.entry(cause).or_default();
            if masks.is_empty() {
                energy.offered_uj += budget;
                energy.ground_uj += budget;
                continue;
            }
            let mut field_counts: BTreeMap<HexId, u64> = BTreeMap::new();
            for (&key, bits) in &masks {
                *field_counts.entry(key.hex).or_default() += patch::count(bits);
            }
            let mut plans = BTreeMap::new();
            let mut weighted_total = 0u128;
            for (&hex, &count) in &field_counts {
                checkpoint.field(self, hex);
                self.ensure_field(grid, hex, baseline)
                    .map_err(|e| e.to_string())?;
                let field = &self.fields[&hex];
                let weight = (field.reference_cell_area_m2 * AREA_WEIGHT_SCALE).round();
                if !weight.is_finite() || weight < 1.0 || weight >= u64::MAX as f64 {
                    return Err("Referenzzellfläche außerhalb des Wärme-Verteilrasters".into());
                }
                let weighted = u128::from(weight as u64) * u128::from(count);
                weighted_total = weighted_total
                    .checked_add(weighted)
                    .ok_or("Treffermaske zu groß")?;
                plans.insert(
                    hex,
                    (weighted, rules.for_cell_area(field.reference_cell_area_m2)?),
                );
            }
            let mut cumulative = 0u128;
            let mut paid = 0u128;
            let mut field_energy = BTreeMap::new();
            for (&hex, (weight, _)) in &plans {
                cumulative += *weight;
                let upto = budget
                    .checked_mul(cumulative)
                    .ok_or("Trefferenergie zu groß")?
                    / weighted_total;
                let share = (upto - paid) as u64;
                paid = upto;
                let count = field_counts[&hex];
                field_energy.insert(hex, (share / count, share % count));
            }
            debug_assert_eq!(paid, budget);
            for (key, bits) in masks {
                let count = patch::count(&bits);
                let (per_cell, extra_left) = field_energy.get_mut(&key.hex).unwrap();
                let extra = (*extra_left).min(count);
                *extra_left -= extra;
                if self.fields[&key.hex].completed {
                    let wasted = u128::from(*per_cell) * u128::from(count) + u128::from(extra);
                    energy.offered_uj += wasted;
                    energy.ground_uj += wasted;
                    continue;
                }
                checkpoint.patch(self, key);
                let (boosted, normal) = split_first(&bits, extra);
                let cell_rules = &plans[&key.hex].1;
                for (selection, raw) in [(boosted, per_cell.saturating_add(1)), (normal, *per_cell)]
                {
                    if raw == 0 || patch::count(&selection) == 0 {
                        continue;
                    }
                    let mut tally = HeatAccounting::default();
                    let mut bad = None;
                    let result = self
                        .depth
                        .edit_mask(key, &selection, baseline, |col, prior, n| {
                            match melt_cell(col, prior, hit.thermal.family, raw, cell_rules) {
                                Ok(melt) => {
                                    tally.add(melt.energy, n);
                                    melt.next
                                }
                                Err(err) => {
                                    bad = Some(err);
                                    DepthCell {
                                        removed_mm: u32::MAX,
                                        residual_heat_uj: 1,
                                    }
                                }
                            }
                        })
                        .map_err(|err| bad.unwrap_or(err).to_string())?;
                    energy.add(tally, 1);
                    let removed = result.removed_mm_cells();
                    if removed.iter().any(|&v| v > 0) {
                        plus(
                            &mut self.fields.get_mut(&key.hex).unwrap().removed_mm_cells,
                            removed,
                        );
                        plus(direct.entry((key.hex, cause)).or_default(), removed);
                        last_cause.insert(key.hex, cause);
                        let area = self.fields[&key.hex].reference_cell_area_m2;
                        for material in MaterialId::ALL {
                            let i = material.index();
                            if let Some((x, y)) = result.representative_removed[i] {
                                if removed[i] > 0 {
                                    let local = patch::cell_center(
                                        i32::from(key.x) * patch::PATCH_CELLS as i32 + i32::from(x),
                                        i32::from(key.y) * patch::PATCH_CELLS as i32 + i32::from(y),
                                    );
                                    record_contact(
                                        &mut report.contacts,
                                        VolumeContactSample {
                                            cause,
                                            material,
                                            key,
                                            direction: grid.from_local(key.hex, local),
                                            patch_direct_m3: removed[i] as f64 * area / 1000.,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut completions = BTreeMap::new();
        for (&hex, &cause) in &last_cause {
            let field = self.fields.get_mut(&hex).unwrap();
            let init: u128 = field.initial_mm_cells.iter().sum();
            let removed: u128 = field.removed_mm_cells.iter().sum();
            if removed * PERCENT_SCALE >= init * self.finish_ppm {
                let auto = field.remaining();
                field.removed_mm_cells = field.initial_mm_cells;
                field.completed = true;
                completions.insert((hex, cause), auto);
                let keys: Vec<_> = self.depth.changed_keys_in_hex(hex).collect();
                for key in keys {
                    checkpoint.patch(self, key);
                    self.depth.forget_patch(key);
                }
                self.raster_cache.remove(&hex);
            }
        }
        for ((hex, cause), removed) in direct {
            let field = &self.fields[&hex];
            let auto = completions.remove(&(hex, cause));
            report.deltas.push(VolumeDelta {
                hex,
                cause,
                direct_mm_cells: removed,
                auto_mm_cells: auto.unwrap_or_default(),
                hex_removed_mm_cells: field.removed_mm_cells,
                initial_mm_cells: field.initial_mm_cells,
                reference_cell_area_m2: field.reference_cell_area_m2,
                completed: auto.is_some(),
            });
        }
        debug_assert!(
            report
                .heat
                .values()
                .all(|h| h.offered_uj == h.applied_uj + h.blocked_uj + h.ground_uj)
        );
        Ok(report)
    }
}

fn validate_heat_region(
    key: PatchKey,
    region: super::depth_store::Region,
    cell: DepthCell,
    baseline: &impl Baseline,
    rules: &CellRules,
) -> Result<(), DepthError> {
    if cell == DepthCell::FINISHED {
        return Ok(());
    }
    let uniform = if region.size == 1 {
        Some(baseline.column(key, region.x, region.y))
    } else {
        baseline.uniform(key, region)
    };
    if let Some(column) = uniform {
        if column.total_depth_mm() == 0 && cell != DepthCell::UNCHANGED {
            return Err(DepthError::Cell(
                "Wärmerest oder Abtrag auf eisfreier Baseline",
            ));
        }
        melt_cell(&column, cell, ToolFamily::Breath, 0, rules)?;
    } else {
        let n = region.size / 2;
        for dy in [0, n] {
            for dx in [0, n] {
                validate_heat_region(
                    key,
                    super::depth_store::Region {
                        x: region.x + dx,
                        y: region.y + dy,
                        size: n,
                    },
                    cell,
                    baseline,
                    rules,
                )?;
            }
        }
    }
    Ok(())
}

/// Separate first n set bits in key/row/column order. No stateful per-group
/// callback allocation; quotient and remainder sum to exactly the incident
/// field budget even if adaptive nodes have different levels of detail.
fn split_first(mask: &PatchBits, mut n: u64) -> (PatchBits, PatchBits) {
    let mut first = patch::EMPTY;
    let mut rest = *mask;
    for (index, row) in mask.iter().enumerate() {
        if n == 0 {
            break;
        }
        let count = u64::from(row.count_ones());
        if n >= count {
            first[index] = *row;
            rest[index] = 0;
            n -= count;
        } else {
            let mut remaining = *row;
            for _ in 0..n {
                remaining &= remaining - 1;
            }
            first[index] = *row & !remaining;
            rest[index] = remaining;
            break;
        }
    }
    (first, rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        planet::depth_store::{Layer, Region},
        session::types::PlayerId,
    };
    use bevy::math::DVec3;

    #[test]
    fn exact_fractional_heat_and_layer_crossing() {
        let c = Column::new(vec![
            Layer {
                material: 4,
                depth_mm: 5,
            },
            Layer {
                material: 0,
                depth_mm: 2,
            },
        ])
        .unwrap();
        let mut rules = CellRules {
            cost_mm_q: [7 * EFF_SCALE; 8],
            efficiency_q: [[EFF_SCALE; 7]; 8],
        };
        rules.cost_mm_q[0] = 3 * EFF_SCALE;
        rules.efficiency_q[4][ToolFamily::Flame as usize] = EFF_SCALE / 2;
        let r = melt_cell(&c, DepthCell::UNCHANGED, ToolFamily::Flame, 22, &rules).unwrap();
        assert_eq!(r.next.removed_mm, 3);
        assert_eq!(r.next.residual_heat_uj, EFF_SCALE);
        assert_eq!(r.energy.applied_uj, 22);
        let mut pulse = DepthCell::UNCHANGED;
        for _ in 0..22 {
            pulse = melt_cell(&c, pulse, ToolFamily::Flame, 1, &rules)
                .unwrap()
                .next;
        }
        assert_eq!(pulse, r.next);
        let r = melt_cell(&c, r.next, ToolFamily::Flame, 100, &rules).unwrap();
        assert_eq!(r.next, DepthCell::FINISHED);
        assert_eq!(r.energy.applied_uj, 54);
        assert_eq!(r.energy.ground_uj, 46);
        assert_eq!(c.material_mm(r.next), [0; 8]);
        rules.efficiency_q[4][ToolFamily::Breath as usize] = 0;
        let existing = DepthCell {
            removed_mm: 2,
            residual_heat_uj: 123,
        };
        let blocked = melt_cell(&c, existing, ToolFamily::Breath, 50, &rules).unwrap();
        assert_eq!(blocked.next, existing);
        assert_eq!(blocked.energy.blocked_uj, 50);
        assert!(
            melt_cell(
                &c,
                DepthCell {
                    removed_mm: 2,
                    residual_heat_uj: 7 * EFF_SCALE
                },
                ToolFamily::Flame,
                0,
                &rules
            )
            .is_err()
        );
    }

    struct Flat;
    impl Baseline for Flat {
        fn column(&self, _: PatchKey, _: u8, _: u8) -> Column {
            Column::new(vec![Layer {
                material: 0,
                depth_mm: 1,
            }])
            .unwrap()
        }
        fn uniform(&self, key: PatchKey, r: Region) -> Option<Column> {
            Some(self.column(key, r.x, r.y))
        }
    }
    fn rules() -> ThermalRules {
        ThermalRules {
            heat_per_m3: [1.0; 8],
            efficiency_q: [[EFF_SCALE; 7]; 8],
        }
    }
    fn hit(center: DVec3, radius_m: f64, who: PlayerId, energy_uj: u64) -> VolumeHit {
        VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(who),
                shape: HitShape::Disc { center, radius_m },
                thermal: None,
                max_area_m2: None,
            },
            thermal: ThermalHit {
                family: ToolFamily::Flame,
                energy_uj,
            },
        }
    }

    /// Independent, former full-scan formula (not the cached implementation).
    fn assert_statistics_match_scan(world: &ExcavationWorld) {
        let mut removed = 0.0;
        let mut fraction = 0.0;
        let mut completed = 0;
        let mut fields = 0;
        for (_, field) in world.field_ledgers() {
            removed += field.removed_mm_cells.iter().sum::<u128>() as f64
                * field.reference_cell_area_m2 / 1000.0;
            let initial = field.initial_mm_cells.iter().sum::<u128>();
            fraction += if initial == 0 { 1.0 } else {
                field.removed_mm_cells.iter().sum::<u128>() as f64 / initial as f64
            };
            completed += field.completed as usize;
            fields += 1;
        }
        let stats = world.statistics();
        // Both add the same non-negative per-field values. Pairwise grouping
        // changes only f64 addition order: bound by the operations of the old
        // linear sum plus the 32-level tree. Zero must remain exactly zero.
        let rounding = f64::EPSILON * (fields as f64 + f64::from(u32::BITS) + 2.0);
        assert!((stats.removed_m3 - removed).abs() <= removed.abs() * rounding,
            "cached {:?} != full-scan m3 {removed}", stats);
        assert!((stats.field_progress_sum - fraction).abs() <= fraction.abs() * rounding,
            "cached {:?} != full-scan fraction {fraction}", stats);
        assert_eq!(stats.completed_count, completed);
        assert_eq!(world.completed_count(), completed);
    }

    fn assert_same_statistics(a: &ExcavationWorld, b: &ExcavationWorld) {
        assert_eq!(a.statistics().removed_m3.to_bits(), b.statistics().removed_m3.to_bits());
        assert_eq!(a.statistics().field_progress_sum.to_bits(), b.statistics().field_progress_sum.to_bits());
        assert_eq!(a.completed_count(), b.completed_count());
        assert_statistics_match_scan(a);
        assert_statistics_match_scan(b);
    }

    struct ManyLayers;
    impl Baseline for ManyLayers {
        fn column(&self, key: PatchKey, _: u8, _: u8) -> Column {
            // Deliberately different field depths and reference cell areas.
            // Actual E97 cuts, on all eight stable material IDs.
            Column::new((0..MATERIAL_COUNT).map(|material| Layer {
                material: material as u8,
                depth_mm: 1 + key.hex.0 % 3,
            }).collect()).unwrap()
        }
        fn uniform(&self, key: PatchKey, r: Region) -> Option<Column> {
            Some(self.column(key, r.x, r.y))
        }
    }

    #[test]
    fn e230_statistics_real_early_late_hits_and_reverse_restore() {
        let grid = PlanetGrid::new(1.0, 0.2);
        assert_eq!(grid.len(), 42);
        let mut rules = rules();
        rules.heat_per_m3 = [1000.0; MATERIAL_COUNT];
        let mut world = ExcavationWorld::new(98.0).unwrap();
        assert_statistics_match_scan(&world);
        assert!(world.statistics.is_none());
        let first = HexId(0);
        // A genuine residual-only hit must not invent volume.
        let report = world.apply(&grid, &ManyLayers, &rules,
            &[hit(grid.center(first), 0.045, PlayerId::HOST, 1)]).unwrap();
        assert!(report.deltas.is_empty());
        assert!(world.field(first).is_some());
        assert!(world.depth.changed_keys_in_hex(first).count() > 0);
        assert_statistics_match_scan(&world);
        assert!(world.statistics.is_none());

        let shifted = grid.from_local(first, bevy::math::DVec2::new(0.12, 0.0));
        assert_eq!(grid.hex_at(shifted), first);
        // Two separate real causes in one field/tick must use one absolute leaf,
        // not add the duplicated cumulative hex amount in each receipt row.
        let report = world.apply(&grid, &ManyLayers, &rules, &[
            hit(grid.center(first), 0.045, PlayerId::HOST, 1_000_000),
            hit(shifted, 0.045, PlayerId::GUEST, 1_000_000),
        ]).unwrap();
        assert_eq!(report.deltas.len(), 2);
        assert!(report.deltas.iter().all(|d| d.hex == first && !d.completed));
        assert!(world.statistics().removed_m3 > 0.0);
        assert_eq!(world.completed_count(), 0);
        assert_statistics_match_scan(&world);
        let younger = world.statistics();

        // Aged round via real broad E97 disc work, not pre-filled ledgers.
        // All but the final few field centers are visited; coverage may also
        // legitimately cut the bordering cells of their neighbors.
        for hex in grid.ids().take(grid.len() - 4) {
            let center = grid.center(hex);
            let radius = grid.corners(hex).iter()
                .map(|&d| center.angle_between(d) * grid.radius())
                .fold(0.0, f64::max) + 0.035;
            world.apply(&grid, &ManyLayers, &rules,
                &[hit(center, radius, PlayerId::HOST, 1_000_000_000)]).unwrap();
            assert_statistics_match_scan(&world);
        }
        assert!(world.completed_count() >= grid.len() / 2);
        assert!(world.statistics().removed_m3 > younger.removed_m3);
        assert!(world.statistics().field_progress_sum > younger.field_progress_sum);
        assert!(world.field_ledgers().any(|(_, f)| f.removed_mm_cells.iter().all(|&v| v > 0)));

        // Actual save/snapshot reconstruction entry points in reverse ledger
        // order. With fixed key grouping, derived floats must match bitwise
        // regardless of the order or batching of real committed updates.
        let mut joined = ExcavationWorld::new(98.0).unwrap();
        for key in world.depth().changed_keys() {
            joined.depth_mut().install_patch(key, &world.depth().snapshot_patch(key)).unwrap();
        }
        let ledgers = world.field_ledgers().map(|(hex, f)| (hex, f.clone())).collect::<Vec<_>>();
        for (hex, field) in ledgers.into_iter().rev() {
            joined.install_field_ledger(&grid, &ManyLayers, hex, field).unwrap();
        }
        joined.validate_restored(&ManyLayers, &rules).unwrap();
        assert_eq!(joined.field_ledgers().collect::<Vec<_>>(), world.field_ledgers().collect::<Vec<_>>());
        assert_same_statistics(&world, &joined);
    }

    #[test]
    fn actual_grid_two_players_overlap_neighbour_edge_and_restore() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let h = HexId(0);
        let n = grid.neighbors(h)[0];
        let neighbor = grid.center(n);
        let mut w = ExcavationWorld::new(98.0).unwrap();
        let first = hit(grid.center(h), 0.065, PlayerId::HOST, 1_000_000);
        let second = hit(grid.center(h), 0.065, PlayerId::GUEST, 1_000_000);
        let out = w.apply(&grid, &Flat, &rules(), &[first, second]).unwrap();
        assert_eq!(out.deltas.len(), 1);
        assert_eq!(out.deltas[0].cause, Cause::Player(PlayerId::HOST));
        assert!(out.deltas[0].direct_mm_cells[0] > 0);
        assert_statistics_match_scan(&w);
        assert_eq!(
            out.heat[&Cause::Player(PlayerId::GUEST)].ground_uj,
            1_000_000
        );
        assert!(w.field(n).is_none());
        assert!(
            w.apply(&grid, &Flat, &rules(), &[second])
                .unwrap()
                .deltas
                .is_empty()
        );

        let mid = (grid.center(h) + neighbor).normalize();
        let lane = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Dev,
                shape: HitShape::Lane {
                    from: mid.lerp(grid.center(h), 0.2).normalize(),
                    to: mid.lerp(neighbor, 0.2).normalize(),
                    width_m: 0.18,
                },
                thermal: None,
                max_area_m2: None,
            },
            thermal: ThermalHit {
                family: ToolFamily::Flame,
                energy_uj: 1_000_000,
            },
        };
        let report = w.apply(&grid, &Flat, &rules(), &[lane]).unwrap();
        assert_eq!(
            report
                .deltas
                .iter()
                .map(|d| d.hex)
                .collect::<std::collections::BTreeSet<_>>(),
            [h, n].into_iter().collect()
        );
        for (_, f) in w.field_ledgers() {
            assert_eq!(
                f.initial_mm_cells[0],
                f.removed_mm_cells[0] + f.remaining()[0]
            );
            assert!(!f.completed);
        }
        let mut joined = ExcavationWorld::new(98.0).unwrap();
        for key in w.depth().changed_keys() {
            joined
                .depth_mut()
                .install_patch(key, &w.depth().snapshot_patch(key))
                .unwrap();
        }
        for (hex, f) in w.field_ledgers() {
            joined
                .install_field_ledger(&grid, &Flat, hex, f.clone())
                .unwrap();
        }
        joined.validate_restored(&Flat, &rules()).unwrap();
        assert_eq!(
            joined.field_ledgers().collect::<Vec<_>>(),
            w.field_ledgers().collect::<Vec<_>>()
        );
        assert_same_statistics(&w, &joined);
        for key in w.depth().changed_keys() {
            assert_eq!(
                joined.depth().snapshot_patch(key),
                w.depth().snapshot_patch(key)
            );
        }
    }

    #[test]
    fn atomic_absolute_replica_deltas_and_implicit_completion() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let h = HexId(0);
        let mut host = ExcavationWorld::new(98.0).unwrap();
        let mut guest = ExcavationWorld::new(98.0).unwrap();
        let a = hit(grid.center(h), 0.065, PlayerId::HOST, 1_000_000);
        host.apply(&grid, &Flat, &rules(), &[a]).unwrap();
        let keys = host.depth.take_dirty();
        let tiles: Vec<_> = keys
            .into_iter()
            .map(|key| (key, host.depth.snapshot_patch(key)))
            .collect();
        let ledgers = vec![(h, host.field(h).unwrap().clone())];
        assert!(!tiles.is_empty());
        guest
            .install_replica_update(&grid, &Flat, &rules(), &tiles, &ledgers)
            .unwrap();
        assert_eq!(guest.field(h), host.field(h));
        assert_same_statistics(&host, &guest);
        let before_stats = guest.statistics();
        assert!(guest.depth.take_dirty().is_empty());
        // Replay absolute state (network seq dedup happens in E103): no new volume.
        guest
            .install_replica_update(&grid, &Flat, &rules(), &tiles, &ledgers)
            .unwrap();
        assert_eq!(guest.statistics(), before_stats);
        assert_same_statistics(&host, &guest);
        let before: Vec<_> = guest
            .depth
            .changed_keys()
            .map(|k| (k, guest.depth.snapshot_patch(k)))
            .collect();
        let mut wrong = ledgers.clone();
        wrong[0].1.removed_mm_cells[0] += 1;
        // A legitimate first tile plus invalid ledger never partially installs.
        assert!(
            guest
                .install_replica_update(&grid, &Flat, &rules(), &tiles, &wrong)
                .is_err()
        );
        assert_eq!(guest.field(h), host.field(h));
        assert_eq!(guest.statistics(), before_stats);
        assert_same_statistics(&host, &guest);
        for (k, b) in before {
            assert_eq!(guest.depth.snapshot_patch(k), b);
        }
        assert!(
            guest
                .install_replica_update(&grid, &Flat, &rules(), &tiles, &[])
                .is_err()
        );
        assert!(guest.depth.take_dirty().is_empty());

        // Host completion is represented by full aggregate and no individual
        // details. Guest discards all previously installed partial columns.
        let mut closed = host.field(h).unwrap().clone();
        closed.completed = true;
        closed.removed_mm_cells = closed.initial_mm_cells;
        guest
            .install_replica_update(&grid, &Flat, &rules(), &[], &[(h, closed.clone())])
            .unwrap();
        assert_eq!(guest.field(h), Some(&closed));
        assert_statistics_match_scan(&guest);
        assert_eq!(guest.completed_count(), 1);
        let closed_stats = guest.statistics();
        assert_eq!(guest.depth.changed_keys_in_hex(h).count(), 0);
        assert!(guest.depth.take_dirty().is_empty());
        assert!(
            guest
                .install_replica_update(&grid, &Flat, &rules(), &tiles, &ledgers)
                .is_err()
        );
        assert_eq!(guest.statistics(), closed_stats);
        assert_statistics_match_scan(&guest);
        assert_eq!(guest.depth_at(&grid, &Flat, grid.center(h)).unwrap(), 0.0);
        assert_eq!(
            guest.exposed_at(&grid, &Flat, grid.center(h)).unwrap(),
            None
        );
        guest.validate_restored(&Flat, &rules()).unwrap();
    }

    #[test]
    fn e230_statistics_invalid_late_field_in_absolute_update_never_publishes() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let first = HexId(0);
        let last = grid.neighbors(first)[0];
        let mut host = ExcavationWorld::new(98.0).unwrap();
        host.apply(&grid, &Flat, &rules(), &[
            hit(grid.center(first), 0.065, PlayerId::HOST, 1_000_000),
            hit(grid.center(last), 0.065, PlayerId::GUEST, 1_000_000),
        ]).unwrap();
        let tiles = host.depth().changed_keys().map(|k| (k, host.depth().snapshot_patch(k))).collect::<Vec<_>>();
        let ledgers = host.field_ledgers().map(|(h, f)| (h, f.clone())).collect::<Vec<_>>();
        assert_eq!(ledgers.len(), 2);
        let mut corrupt = ledgers.clone();
        // Both actual tiles pass their validation. The first field's ledger
        // is installed inside the private transaction before the higher ID
        // fails the final measured-tile equality test.
        corrupt.last_mut().unwrap().1.removed_mm_cells[0] += 1;
        let mut guest = ExcavationWorld::new(98.0).unwrap();
        assert!(guest.install_replica_update(&grid, &Flat, &rules(), &tiles, &corrupt).is_err());
        assert_eq!(guest.field_ledgers().count(), 0);
        assert_eq!(guest.depth.stats().patches, 0);
        assert!(guest.statistics.is_none());
        assert_statistics_match_scan(&guest);
        guest.install_replica_update(&grid, &Flat, &rules(), &tiles, &ledgers).unwrap();
        assert_same_statistics(&host, &guest);
        guest.install_replica_update(&grid, &Flat, &rules(), &tiles, &ledgers).unwrap();
        assert_same_statistics(&host, &guest);
    }

    #[test]
    fn e230_statistics_zero_initial_field_preserves_old_progress_semantics() {
        struct NoIce;
        impl Baseline for NoIce {
            fn column(&self, _: PatchKey, _: u8, _: u8) -> Column {
                Column::new(Vec::new()).unwrap()
            }
            fn uniform(&self, key: PatchKey, r: Region) -> Option<Column> {
                Some(self.column(key, r.x, r.y))
            }
        }
        let grid = PlanetGrid::new(4.0, 12.0);
        let h = HexId(0);
        let mut world = ExcavationWorld::new(98.0).unwrap();
        let report = world.apply(&grid, &NoIce, &rules(),
            &[hit(grid.center(h), 0.065, PlayerId::HOST, 10_000)]).unwrap();
        assert!(report.deltas.is_empty());
        // Preserve the existing FieldLedger::fraction_removed convention
        // for touched zero-mass fields without granting any completion.
        assert_eq!(world.statistics().field_progress_sum, 1.0);
        assert_eq!(world.statistics().removed_m3, 0.0);
        assert_eq!(world.completed_count(), 0);
        assert_statistics_match_scan(&world);
    }

    #[test]
    fn threshold_exact_once_completion_does_not_spill_into_neighbor() {
        let grid = PlanetGrid::new(1.0, 1.0);
        let h = HexId(0);
        let mut w = ExcavationWorld::new(98.0).unwrap();
        w.ensure_field(&grid, h, &Flat).unwrap();
        let initial = w.fields[&h].initial_mm_cells[0];
        let target = (initial * 98).div_ceil(100);
        let center = grid.from_local(h, patch::cell_center(0, 0));
        let rows = Rows::of_hex(&grid, h);
        let mut seed_left = (target - 1) as u64;
        // Test fixture only: create a real masked 98%-minus-one state; leave
        // center cell untouched, then use an ordinary thermal Disc hit.
        rows.for_each_patch(None, |x, y, bits| {
            let mut bits = *bits;
            if x == 0 && y == 0 {
                bits[0] &= !1;
            }
            let n = seed_left.min(patch::count(&bits));
            seed_left -= n;
            let (selected, _) = split_first(&bits, n);
            let d = w
                .depth
                .edit_mask(PatchKey { hex: h, x, y }, &selected, &Flat, |_, _, _| {
                    DepthCell::FINISHED
                })
                .unwrap();
            w.fields.get_mut(&h).unwrap().removed_mm_cells[0] += d.removed_mm_cells()[0];
        });
        assert_eq!(seed_left, 0);
        assert_eq!(w.fields[&h].removed_mm_cells[0], target - 1);
        let out = w
            .apply(
                &grid,
                &Flat,
                &rules(),
                &[
                    hit(center, 0.012, PlayerId::HOST, 1_000_000),
                    hit(center, 0.012, PlayerId::GUEST, 1_000_000),
                ],
            )
            .unwrap();
        let completions: Vec<_> = out.deltas.iter().filter(|d| d.completed).collect();
        assert_eq!(completions.len(), 1);
        assert_eq!(completions[0].direct_mm_cells[0], 1);
        assert_eq!(completions[0].auto_mm_cells[0], initial - target);
        assert_eq!(w.fields[&h].remaining(), [0; 8]);
        assert!(w.is_complete(h));
        assert_statistics_match_scan(&w);
        assert_eq!(w.completed_count(), 1);
        assert_eq!(w.depth.changed_keys_in_hex(h).count(), 0);
        assert_eq!(w.fields.len(), 1);
        assert!(
            w.apply(
                &grid,
                &Flat,
                &rules(),
                &[hit(center, 0.012, PlayerId::GUEST, 1_000_000)]
            )
            .unwrap()
            .deltas
            .is_empty()
        );
    }

    #[test]
    fn rejected_atomic_account_booking_rolls_back_excavation() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let hex = HexId(0);
        let mut world = ExcavationWorld::new(98.0).unwrap();
        let a = hit(grid.center(hex), 0.065, PlayerId::HOST, 1_000_000);
        let rejected = world.apply_checked(&grid, &Flat, &rules(), &[a], |report| {
            assert_eq!(report.deltas.len(), 1);
            assert!(report.deltas[0].direct_mm_cells[0] > 0);
            Err("account transaction rejected".into())
        });
        assert!(rejected.is_err());
        assert!(world.field(hex).is_none());
        assert_statistics_match_scan(&world);
        assert_eq!(world.statistics(), ExcavationStatistics::default());
        assert_eq!(world.depth.stats().patches, 0);
        assert!(world.depth.take_dirty().is_empty());
        // Retrying the same valid tick after the rejected wallet write is safe.
        let accepted = world
            .apply_checked(&grid, &Flat, &rules(), &[a], |report| {
                assert_eq!(report.deltas.len(), 1);
                Ok(())
            })
            .unwrap();
        assert_eq!(accepted.deltas.len(), 1);
        assert!(world.field(hex).unwrap().removed_mm_cells[0] > 0);
        assert_statistics_match_scan(&world);
        let before = world.statistics();
        let second = hit(grid.center(grid.neighbors(hex)[0]), 0.065, PlayerId::GUEST, 1_000_000);
        assert!(world.apply_checked(&grid, &Flat, &rules(), &[second], |report| {
            assert_eq!(report.deltas.len(), 1);
            Err("account rejected with existing volume".into())
        }).is_err());
        assert_eq!(world.statistics(), before);
        assert_statistics_match_scan(&world);
    }

    #[test]
    fn whole_tick_rollback_on_invalid_saved_residual() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let first = HexId(0);
        let bad = grid.neighbors(first)[0];
        let mut w = ExcavationWorld::new(98.0).unwrap();
        w.ensure_field(&grid, bad, &Flat).unwrap();
        let invalid = hit(grid.center(bad), 0.065, PlayerId::GUEST, 10_000);
        let masks = w.masks(&grid, invalid);
        for (&key, bits) in &masks {
            w.depth
                .edit_mask(key, bits, &Flat, |_, _, _| DepthCell {
                    removed_mm: 0,
                    residual_heat_uj: u64::MAX,
                })
                .unwrap();
        }
        w.depth.take_dirty();
        let before: Vec<_> = w
            .depth
            .changed_keys()
            .map(|key| (key, w.depth.snapshot_patch(key)))
            .collect();
        assert!(w.validate_restored(&Flat, &rules()).is_err());
        let res = w.apply(
            &grid,
            &Flat,
            &rules(),
            &[
                hit(grid.center(first), 0.065, PlayerId::HOST, 1_000_000),
                invalid,
            ],
        );
        assert!(res.is_err());
        assert!(w.field(first).is_none());
        assert_eq!(w.field(bad).unwrap().removed_mm_cells, [0; 8]);
        assert_statistics_match_scan(&w);
        assert_eq!(
            w.depth.changed_keys().collect::<Vec<_>>(),
            before.iter().map(|(key, _)| *key).collect::<Vec<_>>()
        );
        for (key, bytes) in before {
            assert_eq!(w.depth.snapshot_patch(key), bytes);
        }
        assert!(w.depth.take_dirty().is_empty());
    }
}
