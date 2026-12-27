//! Save format 4. Disk schema is deliberately independent of GameSnapshot,
//! network protocol, guest identity and sequence. Its large field/tile data
//! is length-framed before allocating the decoded world.
use super::depth::{BoundedVec, MAX_SAVE_PAYLOAD, TileBatch, TileKey, TileRecord, TileWriter};
use crate::{
    balancing::{
        Balancing,
        strata::{WorldMode, WorldProfile},
    },
    economy::{ledger::Ledger, volume::VolumeAccounting},
    planet::{
        depth_store::{Baseline, Column, DepthStore, MAX_PATCH_BYTES, PATCH_FORMAT, Region},
        excavation::{ExcavationWorld, FieldLedger, ThermalRules},
        grid::PlanetGrid,
        patch::{PatchBits, PatchKey},
        relief::ReliefWorld,
        strata::{InitialField, StrataWorld},
        volume_round::VolumeRound,
    },
    session::{
        RoundInfo,
        types::{HexId, StateBlob},
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
    time::Instant,
};

// Implementation limits, not gameplay values. Each worker owns a bounded
// E96 column cache; the only shared output is eight exact integer material
// totals plus a cell count per actually stored field, never a world matrix.
const MAX_FIELD_VALIDATION_WORKERS: usize = 8;
const PARALLEL_FIELD_THRESHOLD: usize = 32;
const FIELD_WORK_CHUNK: usize = 4;

/// Only the frozen generator, geometry, relief and field IDs are available to
/// these workers. Serialized FieldLedger values are NOT inputs: every
/// denominator and integer material mass is independently regenerated.
/// Dynamic small chunks avoid a slow polar or rare-material region holding
/// up one fixed worker, while retaining some neighboring cache locality.
fn check_cancel(cancel: Option<&AtomicBool>) -> Result<(), String> {
    if cancel.is_some_and(|c| c.load(Ordering::Acquire)) {
        return Err("Volumen-Staging abgebrochen.".into());
    }
    Ok(())
}
#[cfg(test)]
fn generated_field_totals(
    grid: &PlanetGrid,
    profile: &WorldProfile,
    relief: &ReliefWorld,
    keys: &[HexId],
    workers: usize,
) -> Result<BTreeMap<HexId, InitialField>, String> {
    generated_field_totals_cancellable(grid, profile, relief, keys, workers, None)
}
fn generated_field_totals_cancellable(
    grid: &PlanetGrid,
    profile: &WorldProfile,
    relief: &ReliefWorld,
    keys: &[HexId],
    worker_limit: usize,
    external_cancel: Option<&AtomicBool>,
) -> Result<BTreeMap<HexId, InitialField>, String> {
    check_cancel(external_cancel)?;
    if keys.windows(2).any(|p| p[0] >= p[1]) || keys.iter().any(|h| h.0 as usize >= grid.len()) {
        return Err("Ungültige Feldschlüssel für exakte Generatorprüfung.".into());
    }
    if keys.is_empty() {
        return Ok(BTreeMap::new());
    }
    let workers = worker_limit
        .clamp(1, MAX_FIELD_VALIDATION_WORKERS)
        .min(keys.len());
    let next = AtomicUsize::new(0);
    let canceled = AtomicBool::new(false);
    thread::scope(|scope| {
        let mut jobs = Vec::with_capacity(workers);
        let mut first_error = None;
        for id in 0..workers {
            let next = &next;
            let canceled = &canceled;
            let name = format!("eisplanet-feldpruefung-{id}");
            let job = thread::Builder::new().name(name).spawn_scoped(
                scope,
                move || -> Result<Vec<(HexId, InitialField)>, String> {
                    // No shared mutex around generated columns. All workers
                    // independently use the same validated profile and ground.
                    let world = StrataWorld::new(profile)?;
                    let baseline = world.baseline(grid, relief);
                    let mut local = Vec::new();
                    while !canceled.load(Ordering::Relaxed) {
                        check_cancel(external_cancel)?;
                        let start = next.fetch_add(FIELD_WORK_CHUNK, Ordering::Relaxed);
                        if start >= keys.len() {
                            break;
                        }
                        let end = (start + FIELD_WORK_CHUNK).min(keys.len());
                        for &hex in &keys[start..end] {
                            check_cancel(external_cancel)?;
                            if canceled.load(Ordering::Relaxed) {
                                break;
                            }
                            local.push((hex, baseline.initial_field(hex)));
                        }
                    }
                    Ok(local)
                },
            );
            match job {
                Ok(job) => jobs.push(job),
                Err(error) => {
                    canceled.store(true, Ordering::Relaxed);
                    first_error = Some(format!(
                        "Exakte Feldprüfung konnte nicht gestartet werden: {error}"
                    ));
                    break;
                }
            }
        }
        let mut exact = BTreeMap::new();
        // Explicitly join every started worker even on an earlier failure;
        // otherwise scope's implicit join could rethrow a second worker panic.
        for job in jobs {
            match job.join() {
                Ok(Ok(local)) if first_error.is_none() => {
                    for (hex, mass) in local {
                        if exact.insert(hex, mass).is_some() {
                            first_error = Some("Doppelte regenerierte Feldbilanz.".into());
                            canceled.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
                Ok(Ok(_)) => {}
                Ok(Err(error)) => {
                    first_error.get_or_insert(error);
                    canceled.store(true, Ordering::Relaxed);
                }
                Err(_) => {
                    first_error
                        .get_or_insert_with(|| "Exakte Generator-Feldprüfung abgebrochen.".into());
                    canceled.store(true, Ordering::Relaxed);
                }
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }
        check_cancel(external_cancel)?;
        if exact.len() != keys.len() {
            return Err("Unvollständige regenerierte Feldbilanz.".into());
        }
        Ok(exact)
    })
}

/// Delegate all actual column/region queries to the unchanged generator.
/// E97 still checks actual clipped mask counts against these independently
/// computed totals and persisted masses, then validates every sparse
/// patch, remaining material and sub-mm heat; only expensive denominator
/// re-generation is shared between workers.
struct GeneratedTotals<'a, B> {
    baseline: &'a B,
    exact: BTreeMap<HexId, InitialField>,
}
impl<B: Baseline> Baseline for GeneratedTotals<'_, B> {
    fn column(&self, key: PatchKey, x: u8, y: u8) -> Column {
        self.baseline.column(key, x, y)
    }
    fn uniform(&self, key: PatchKey, region: Region) -> Option<Column> {
        self.baseline.uniform(key, region)
    }
    fn initial_field_totals(&self, hex: HexId) -> Option<(u64, [u128; 8])> {
        self.exact
            .get(&hex)
            .map(|field| (field.cells, field.mm_cells))
    }
}

// Body version independent of the EISPLAN1 envelope. Fixed-size section
// header: metadata bytes, field bytes, world bytes (Area mask or DPT1).
const MAGIC: &[u8; 4] = b"SV41";
const HEADER: usize = 16;
const FIELD_BYTES: usize = 4 + 8 * 16 * 2 + 8 + 8 + 1;

#[derive(Clone, Debug)]
pub(crate) struct SaveSnapshot {
    pub balancing: Balancing,
    pub states: Vec<StateBlob>,
    pub world: SavedWorld,
}
#[derive(Clone, Debug)]
pub(crate) enum SavedWorld {
    SurfaceLegacy { ice: Vec<u8> },
    Volume(VolumeSave),
}
impl SavedWorld {
    pub fn mode(&self) -> WorldMode {
        match self {
            Self::SurfaceLegacy { .. } => WorldMode::SurfaceLegacy,
            Self::Volume(_) => WorldMode::Volume,
        }
    }
}
impl SaveSnapshot {
    pub fn surface(balancing: Balancing, ice: Vec<u8>, states: Vec<StateBlob>) -> Self {
        Self {
            balancing,
            states,
            world: SavedWorld::SurfaceLegacy { ice },
        }
    }
    pub fn surface_ice(&self) -> Option<&[u8]> {
        match &self.world {
            SavedWorld::SurfaceLegacy { ice } => Some(ice),
            _ => None,
        }
    }
}

/// The exact E97 field-ledger units. No independently recalculated floating
/// volume, no field per unseen cell. These fields are still semantically
/// validated against the generated baseline by E97 before installation.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DepthFieldV1 {
    pub hex: HexId,
    pub initial_mm_cells: [u128; 8],
    pub removed_mm_cells: [u128; 8],
    pub reference_cell_area_m2: f64,
    pub valid_count: u64,
    pub completed: bool,
}
impl DepthFieldV1 {
    fn validate(&self, hex_count: usize) -> Result<(), String> {
        // u32::MAX is the E94 FINISHED sentinel, not a physical thickness.
        let max_total = u128::from(self.valid_count) * u128::from(u32::MAX - 1);
        let initial_sum = self
            .initial_mm_cells
            .iter()
            .try_fold(0u128, |sum, &n| sum.checked_add(n));
        if self.hex.0 as usize >= hex_count
            || self.valid_count == 0
            || !self.reference_cell_area_m2.is_finite()
            || self.reference_cell_area_m2 <= 0.
            || initial_sum.is_none_or(|sum| sum > max_total)
            || self
                .removed_mm_cells
                .iter()
                .zip(self.initial_mm_cells)
                .any(|(&removed, initial)| removed > initial)
            || (self.completed && self.initial_mm_cells != self.removed_mm_cells)
        {
            return Err(format!("Ungültige Volumen-Feldbilanz {}.", self.hex.0));
        }
        Ok(())
    }
    fn append(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.hex.0.to_le_bytes());
        for n in self
            .initial_mm_cells
            .into_iter()
            .chain(self.removed_mm_cells)
        {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.extend_from_slice(&self.reference_cell_area_m2.to_le_bytes());
        out.extend_from_slice(&self.valid_count.to_le_bytes());
        out.push(u8::from(self.completed));
    }
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != FIELD_BYTES {
            return Err("Unvollständige Volumen-Feldbilanz.".into());
        }
        let hex = HexId(u32::from_le_bytes(bytes[..4].try_into().unwrap()));
        let initial_mm_cells = std::array::from_fn(|i| {
            u128::from_le_bytes(bytes[4 + 16 * i..4 + 16 * (i + 1)].try_into().unwrap())
        });
        let removed_mm_cells = std::array::from_fn(|i| {
            u128::from_le_bytes(bytes[132 + 16 * i..132 + 16 * (i + 1)].try_into().unwrap())
        });
        let reference_cell_area_m2 = f64::from_le_bytes(bytes[260..268].try_into().unwrap());
        let valid_count = u64::from_le_bytes(bytes[268..276].try_into().unwrap());
        let completed = match bytes[276] {
            0 => false,
            1 => true,
            _ => return Err("Ungültiger Feldabschlussmarker.".into()),
        };
        Ok(Self {
            hex,
            initial_mm_cells,
            removed_mm_cells,
            reference_cell_area_m2,
            valid_count,
            completed,
        })
    }
}

/// Prepared volume DTO. E102/E103 share the same E94 canonical patch records.
/// Disk revisions must be zero; an independent network epoch assigns revisions.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VolumeSave {
    pub profile: WorldProfile,
    pub fields: Vec<DepthFieldV1>,
    pub tiles: Vec<u8>,
    pub accounting: VolumeAccounting,
    pub simulation_tick: u64,
}
impl VolumeSave {
    /// Capture just changed patches, never all reference cells. `fields` must
    /// already be the authoritative sorted E97 ledger. E101 state is separate.
    pub fn from_store(
        profile: WorldProfile,
        fields: Vec<DepthFieldV1>,
        store: &DepthStore,
        accounting: VolumeAccounting,
        simulation_tick: u64,
    ) -> Result<Self, String> {
        let mut writer = TileWriter::new(MAX_SAVE_PAYLOAD, MAX_PATCH_BYTES)?;
        for key in store.changed_keys() {
            writer.push(TileRecord {
                key: TileKey {
                    hex: key.hex.0,
                    x: key.x,
                    y: key.y,
                },
                revision: 0,
                payload: &store.snapshot_patch(key),
            })?;
        }
        let result = Self {
            profile,
            fields,
            tiles: writer.finish(),
            accounting,
            simulation_tick,
        };
        result.validate_structure()?;
        Ok(result)
    }
    /// Before E97 is wired into the live session this is only byte/DTO/patch
    /// validation, not a claim that field totals match the real generator.
    pub fn validate_structure(&self) -> Result<(), String> {
        self.profile.validate()?;
        let count = expected_hex_count(&self.profile)?;
        validate_fields(&self.fields, count)?;
        validate_tiles(&self.tiles, &self.fields, count)?;
        self.validate_paid_fields()?;
        Ok(())
    }
    /// Real E97 state capture; user-visible coin balance remains the only Ledger.
    pub fn from_excavation(
        profile: &WorldProfile,
        excavation: &ExcavationWorld,
        accounting: &VolumeAccounting,
        simulation_tick: u64,
    ) -> Result<Self, String> {
        let fields = excavation
            .field_ledgers()
            .map(|(hex, field)| DepthFieldV1 {
                hex,
                initial_mm_cells: field.initial_mm_cells,
                removed_mm_cells: field.removed_mm_cells,
                reference_cell_area_m2: field.reference_cell_area_m2,
                valid_count: field.valid_count,
                completed: field.completed,
            })
            .collect();
        Self::from_store(
            profile.clone(),
            fields,
            excavation.depth(),
            accounting.clone(),
            simulation_tick,
        )
    }
    /// A heat-only, incomplete field can have zero removed material and no
    /// corresponding accounting record. All paid material and completed fields
    /// have exact matching receipts; no money inferred from volume on load.
    fn validate_paid_fields(&self) -> Result<(), String> {
        if self
            .accounting
            .last_seq()
            .is_some_and(|seq| seq > self.simulation_tick)
        {
            return Err(
                "Volumenabrechnung liegt nach dem gespeicherten Simulationsschritt.".into(),
            );
        }
        for (hex, paid) in self.accounting.fields() {
            let field = self
                .fields
                .binary_search_by_key(hex, |f| f.hex)
                .ok()
                .map(|i| &self.fields[i])
                .ok_or("Volumenabrechnung ohne Feldbilanz.")?;
            if paid.initial_mm_cells != field.initial_mm_cells
                || paid.paid_mm_cells != field.removed_mm_cells
                || paid.reference_cell_area_m2.to_bits() != field.reference_cell_area_m2.to_bits()
                || paid.completed != field.completed
            {
                return Err(format!("Volumenabrechnung passt nicht zu Feld {}.", hex.0));
            }
        }
        for field in &self.fields {
            if (field.completed || field.removed_mm_cells.iter().any(|&v| v > 0))
                && !self.accounting.fields().contains_key(&field.hex)
            {
                return Err(format!(
                    "Abgerechnete Menge fehlt für Volumenfeld {}.",
                    field.hex.0
                ));
            }
        }
        Ok(())
    }
    pub fn validate_accounting(
        &self,
        ledger: &Ledger,
        values: &Balancing,
        hex_count: usize,
    ) -> Result<(), String> {
        self.validate_paid_fields()?;
        self.accounting.validate(ledger, hex_count)?;
        self.accounting.validate_wallet(ledger, values)?;
        if self.fields.iter().filter(|f| f.completed).count() != ledger.completed as usize {
            return Err("Volumenabschluss stimmt nicht mit Teamkonto überein.".into());
        }
        if ledger.last_bonus.is_some_and(|(hex, bonus)| {
            !bonus.is_finite()
                || bonus < 0.
                || self
                    .fields
                    .binary_search_by_key(&hex, |f| f.hex)
                    .ok()
                    .is_none_or(|i| !self.fields[i].completed)
        }) {
            return Err("Letzter Volumenbonus verweist nicht auf abgeschlossenes Feld.".into());
        }
        Ok(())
    }
    /// Production disk/guest staging for an actual frozen volume generator.
    /// Full shape, size, mode, cross-field/accounting metadata and keys are
    /// checked before allocating worker caches. Small saves use the existing
    /// serial exact path; large saves and late-world snapshots independently
    /// regenerate just their stored fields in bounded parallel workers.
    pub fn stage_generated_excavation(
        &self,
        grid: &PlanetGrid,
        volume: &VolumeRound,
    ) -> Result<ExcavationWorld, String> {
        self.stage_generated_excavation_cancellable(grid, volume, None)
    }
    pub(crate) fn stage_generated_excavation_cancellable(
        &self,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        cancel: Option<&AtomicBool>,
    ) -> Result<ExcavationWorld, String> {
        check_cancel(cancel)?;
        if self.profile != volume.profile
            || grid.len() != expected_hex_count(&self.profile)?
            || grid.radius() != self.profile.radius_m
        {
            return Err("Volumenprofil passt nicht zum Generator oder Raster.".into());
        }
        self.validate_structure()?;
        let baseline = volume.strata.baseline(grid, &volume.relief);
        let workers = thread::available_parallelism().map_or(1, |n| {
            {
                let n = n.get();
                if cancel.is_some() {
                    n.saturating_sub(1).max(1)
                } else {
                    n
                }
            }
            .min(MAX_FIELD_VALIDATION_WORKERS)
        });
        if self.fields.len() < PARALLEL_FIELD_THRESHOLD || workers < 2 {
            return self.stage_excavation_cancellable(grid, &baseline, &volume.rules, cancel);
        }
        let keys = self
            .fields
            .iter()
            .map(|field| field.hex)
            .collect::<Vec<_>>();
        let started = Instant::now();
        let exact = generated_field_totals_cancellable(
            grid,
            &self.profile,
            &volume.relief,
            &keys,
            workers,
            cancel,
        )?;
        let totals = GeneratedTotals {
            baseline: &baseline,
            exact,
        };
        let denominator_secs = started.elapsed().as_secs_f64();
        let result = self.stage_excavation_cancellable(grid, &totals, &volume.rules, cancel)?;
        bevy::log::info!(
            "Volumen exakte Staging-Prüfung {} Felder, {} Worker, Nenner {:.3}s, vollständig {:.3}s",
            keys.len(),
            workers,
            denominator_secs,
            started.elapsed().as_secs_f64()
        );
        Ok(result)
    }

    /// Produce the real authoritative E97 store, still detached from the app.
    pub fn stage_excavation(
        &self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        rules: &ThermalRules,
    ) -> Result<ExcavationWorld, String> {
        self.stage_excavation_cancellable(grid, baseline, rules, None)
    }
    fn stage_excavation_cancellable(
        &self,
        grid: &PlanetGrid,
        baseline: &impl Baseline,
        rules: &ThermalRules,
        cancel: Option<&AtomicBool>,
    ) -> Result<ExcavationWorld, String> {
        check_cancel(cancel)?;
        if grid.len() != expected_hex_count(&self.profile)? || grid.radius() != self.profile.radius_m
        {
            return Err("Volumenprofil passt nicht zum Raster.".into());
        }
        let mut excavation = ExcavationWorld::new(self.profile.abschluss_prozent)?;
        *excavation.depth_mut() = self.stage_tiles(
            |key| {
                check_cancel(cancel)?;
                ExcavationWorld::valid_mask(grid, key)
            },
            baseline,
        )?;
        for field in &self.fields {
            check_cancel(cancel)?;
            excavation.install_field_ledger(
                grid,
                baseline,
                field.hex,
                FieldLedger {
                    initial_mm_cells: field.initial_mm_cells,
                    removed_mm_cells: field.removed_mm_cells,
                    reference_cell_area_m2: field.reference_cell_area_m2,
                    valid_count: field.valid_count,
                    completed: field.completed,
                },
            )?;
        }
        check_cancel(cancel)?;
        excavation.validate_restored(baseline, rules)?;
        check_cancel(cancel)?;
        Ok(excavation)
    }
    /// E97/E98 provide the valid patch mask and generator baseline. Build a
    /// detached store; any invalid record discards the entire staged store.
    /// E97 additionally verifies exact field totals and residual-heat bounds,
    /// and E101 cross-checks the accounting before committing either state.
    pub fn stage_tiles(
        &self,
        mut valid: impl FnMut(PatchKey) -> Result<PatchBits, String>,
        baseline: &impl Baseline,
    ) -> Result<DepthStore, String> {
        self.validate_structure()?;
        let batch = TileBatch::decode(&self.tiles, MAX_SAVE_PAYLOAD, MAX_PATCH_BYTES)?;
        let mut store = DepthStore::new();
        for record in batch.iter() {
            let key = patch_key(record.key);
            let mask = valid(key)?;
            DepthStore::validate_patch(key, record.payload, &mask, baseline)
                .map_err(|e| format!("Ungültige Tiefenkachel {key:?}: {e}"))?;
            store
                .install_patch(key, record.payload)
                .map_err(|e| format!("Ungültige Tiefenkachel {key:?}: {e}"))?;
        }
        Ok(store)
    }
}
fn patch_key(key: TileKey) -> PatchKey {
    PatchKey {
        hex: HexId(key.hex),
        x: key.x,
        y: key.y,
    }
}
fn expected_hex_count(profile: &WorldProfile) -> Result<usize, String> {
    // Same checked integer subdivision/count as PlanetGrid and profile
    // validation, including calls on a detached/untrusted snapshot.
    PlanetGrid::checked_field_count(profile.radius_m, profile.hex_ziel_m2)
        .map_err(|error| format!("weltprofil.hex_ziel_m2: {error}"))
}
fn validate_fields(fields: &[DepthFieldV1], count: usize) -> Result<(), String> {
    if fields.len() > count {
        return Err("Zu viele Volumen-Feldbilanzen.".into());
    }
    let mut last = None;
    for field in fields {
        field.validate(count)?;
        if last.is_some_and(|id| id >= field.hex) {
            return Err("Doppelte oder unsortierte Volumen-Feldbilanz.".into());
        }
        last = Some(field.hex);
    }
    Ok(())
}
fn decode_fields(bytes: &[u8], count: usize) -> Result<Vec<DepthFieldV1>, String> {
    let header = bytes.get(..4).ok_or("Unvollständige Volumen-Feldliste.")?;
    let n = u32::from_le_bytes(header.try_into().unwrap()) as usize;
    if n > count || n.checked_mul(FIELD_BYTES).and_then(|n| n.checked_add(4)) != Some(bytes.len()) {
        return Err("Ungültige Anzahl/Länge der Volumen-Feldbilanzen.".into());
    }
    // Every fixed-size record and monotonic key is checked before reserving.
    let mut last = None;
    for chunk in bytes[4..].chunks_exact(FIELD_BYTES) {
        let field = DepthFieldV1::parse(chunk)?;
        field.validate(count)?;
        if last.is_some_and(|id| id >= field.hex) {
            return Err("Doppelte oder unsortierte Volumen-Feldbilanz.".into());
        }
        last = Some(field.hex);
    }
    let mut fields = Vec::new();
    fields
        .try_reserve_exact(n)
        .map_err(|_| "Zu wenig Speicher für Feldbilanzen.")?;
    for chunk in bytes[4..].chunks_exact(FIELD_BYTES) {
        fields.push(DepthFieldV1::parse(chunk)?);
    }
    Ok(fields)
}
fn validate_tiles(bytes: &[u8], fields: &[DepthFieldV1], count: usize) -> Result<(), String> {
    let batch = TileBatch::decode(bytes, MAX_SAVE_PAYLOAD, MAX_PATCH_BYTES)?;
    for record in batch.iter() {
        let key = patch_key(record.key);
        if record.revision != 0
            || record.payload == [PATCH_FORMAT, 0]
            || key.hex.0 as usize >= count
        {
            return Err(format!("Ungültige gespeicherte Tiefenkachel {key:?}."));
        }
        let field = fields
            .binary_search_by_key(&key.hex, |f| f.hex)
            .ok()
            .map(|i| &fields[i]);
        if field.is_none_or(|f| f.completed) {
            return Err(format!("Tiefenkachel ohne offene Feldbilanz {key:?}."));
        }
        // E94 checks actual node tag/type structure and canonical compression.
        // Bound transient parsing to one patch; the full store is staged only
        // after E97's frozen baseline/mask is available.
        DepthStore::new()
            .install_patch(key, record.payload)
            .map_err(|e| format!("Ungültige Tiefenkachel {key:?}: {e}"))?;
    }
    Ok(())
}

#[derive(Serialize)]
struct VolumeMetaRef<'a> {
    profile: &'a WorldProfile,
    accounting: &'a VolumeAccounting,
    simulation_tick: u64,
}
#[derive(Deserialize)]
struct VolumeMeta {
    profile: WorldProfile,
    accounting: VolumeAccounting,
    simulation_tick: u64,
}
#[derive(Serialize)]
struct MetaRef<'a> {
    balancing: &'a Balancing,
    mode: WorldMode,
    volume: Option<VolumeMetaRef<'a>>,
    states: &'a [StateBlob],
}
#[derive(Deserialize)]
struct Meta {
    balancing: Balancing,
    mode: WorldMode,
    volume: Option<VolumeMeta>,
    states: Vec<StateBlob>,
}
fn validate_profile(
    profile: &WorldProfile,
    values: &Balancing,
    states: &[StateBlob],
) -> Result<(), String> {
    profile.validate()?;
    profile.strata.validate_homebase(&values.homebase)?;
    profile.strata.validate_catalog(values)?;
    let mut round = states.iter().filter(|b| b.key == "runde");
    let info = round.next().ok_or("Volumenwelt ohne Rundendaten.")?;
    let (info, tail): (RoundInfo, _) =
        postcard::take_from_bytes(&info.data).map_err(|e| format!("Ungültige Rundendaten: {e}"))?;
    if round.next().is_some()
        || !tail.is_empty()
        || info.seed != profile.seed.0
        || f64::from(values.welt.radius_m) != profile.radius_m
        || values.welt.hex_ziel_m2 != profile.hex_ziel_m2
        || values.welt.abschluss_prozent != profile.abschluss_prozent
        || values.welt.gasfeld_chance_pro_hex != profile.gasfeld_chance_pro_hex
    {
        return Err("Eingefrorenes Weltprofil passt nicht zu Runde und Geometrie.".into());
    }
    Ok(())
}

pub(crate) fn encode_payload(snapshot: &SaveSnapshot) -> Result<Vec<u8>, String> {
    let (volume, fields, world): (Option<VolumeMetaRef>, Option<&[DepthFieldV1]>, &[u8]) =
        match &snapshot.world {
            SavedWorld::SurfaceLegacy { ice } => (None, None, ice),
            SavedWorld::Volume(v) => {
                validate_profile(&v.profile, &snapshot.balancing, &snapshot.states)?;
                v.validate_structure()?;
                (
                    Some(VolumeMetaRef {
                        profile: &v.profile,
                        accounting: &v.accounting,
                        simulation_tick: v.simulation_tick,
                    }),
                    Some(&v.fields),
                    &v.tiles,
                )
            }
        };
    let fields_len = match fields {
        Some(f) => f
            .len()
            .checked_mul(FIELD_BYTES)
            .and_then(|n| n.checked_add(4))
            .ok_or("Volumen-Feldliste zu groß.")?,
        None => 0,
    };
    if world.is_empty() {
        return Err("Spielstand ohne Weltdaten.".into());
    }
    let non_meta = HEADER
        .checked_add(fields_len)
        .and_then(|n| n.checked_add(world.len()))
        .ok_or("Spielstand überschreitet 256 MiB.")?;
    let meta_limit = MAX_SAVE_PAYLOAD
        .checked_sub(non_meta)
        .ok_or("Spielstand überschreitet 256 MiB.")?;
    let metadata = postcard::to_io(
        &MetaRef {
            balancing: &snapshot.balancing,
            mode: snapshot.world.mode(),
            volume,
            states: &snapshot.states,
        },
        BoundedVec::new(meta_limit),
    )
    .map_err(|e| format!("Spielstandmetadaten nicht speicherbar (Größenlimit oder Format): {e}"))?
    .into_inner();
    let total = non_meta + metadata.len(); // metadata sink capped this sum
    let mut payload = Vec::new();
    payload
        .try_reserve_exact(total)
        .map_err(|_| "Zu wenig Speicher für Spielstand.")?;
    payload.extend_from_slice(MAGIC);
    payload.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    payload.extend_from_slice(&(fields_len as u32).to_le_bytes());
    payload.extend_from_slice(&(world.len() as u32).to_le_bytes());
    payload.extend_from_slice(&metadata);
    if let Some(fields) = fields {
        payload.extend_from_slice(&(fields.len() as u32).to_le_bytes());
        for field in fields {
            field.append(&mut payload);
        }
    }
    payload.extend_from_slice(world);
    Ok(payload)
}
fn copy_world_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    out.try_reserve_exact(bytes.len())
        .map_err(|_| "Zu wenig Speicher für Weltdaten.")?;
    out.extend_from_slice(bytes);
    Ok(out)
}
pub(crate) fn decode_payload(payload: &[u8]) -> Result<SaveSnapshot, String> {
    if payload.len() < HEADER || payload.len() > MAX_SAVE_PAYLOAD || !payload.starts_with(MAGIC) {
        return Err("Ungültiger V4-Spielstandkopf.".into());
    }
    let sizes: [usize; 3] = std::array::from_fn(|i| {
        u32::from_le_bytes(payload[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize
    });
    if sizes[0] == 0
        || sizes[2] == 0
        || sizes.into_iter().try_fold(HEADER, |n, s| n.checked_add(s)) != Some(payload.len())
    {
        return Err("Ungültige Abschnittslängen im V4-Spielstand.".into());
    }
    let meta_end = HEADER + sizes[0];
    let fields_end = meta_end + sizes[1];
    let (metadata, tail): (Meta, _) = postcard::take_from_bytes(&payload[HEADER..meta_end])
        .map_err(|e| format!("Ungültige V4-Spielstandmetadaten: {e}"))?;
    if !tail.is_empty() {
        return Err("Überzählige V4-Spielstandmetadaten.".into());
    }
    metadata.balancing.validate()?;
    let field_bytes = &payload[meta_end..fields_end];
    let world_bytes = &payload[fields_end..];
    let world = match (metadata.mode, metadata.volume) {
        (WorldMode::SurfaceLegacy, None) if field_bytes.is_empty() => SavedWorld::SurfaceLegacy {
            ice: copy_world_bytes(world_bytes)?,
        },
        (WorldMode::Volume, Some(meta)) => {
            validate_profile(&meta.profile, &metadata.balancing, &metadata.states)?;
            let count = expected_hex_count(&meta.profile)?;
            let fields = decode_fields(field_bytes, count)?;
            validate_tiles(world_bytes, &fields, count)?;
            let volume = VolumeSave {
                profile: meta.profile,
                fields,
                tiles: copy_world_bytes(world_bytes)?,
                accounting: meta.accounting,
                simulation_tick: meta.simulation_tick,
            };
            volume.validate_paid_fields()?;
            SavedWorld::Volume(volume)
        }
        _ => return Err("Spielstandmodus, Profil und Feldliste passen nicht zusammen.".into()),
    };
    Ok(SaveSnapshot {
        balancing: metadata.balancing,
        states: metadata.states,
        world,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        planet::depth_store::{Column, DepthCell, Layer, Region},
    };
    struct Flat;
    impl Baseline for Flat {
        fn column(&self, _: PatchKey, _: u8, _: u8) -> Column {
            Column::new(vec![Layer {
                material: 1,
                depth_mm: 100,
            }])
            .unwrap()
        }
        fn uniform(&self, key: PatchKey, _: Region) -> Option<Column> {
            Some(self.column(key, 0, 0))
        }
    }
    fn fixture() -> SaveSnapshot {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(5), &values.welt).unwrap();
        let key = PatchKey {
            hex: HexId(0),
            x: 0,
            y: 0,
        };
        let mut store = DepthStore::new();
        store
            .edit_mask(key, &[1; 64], &Flat, |_, _, _| DepthCell {
                removed_mm: 6,
                residual_heat_uj: 1234,
            })
            .unwrap();
        let field = DepthFieldV1 {
            hex: key.hex,
            initial_mm_cells: [0, 6400, 0, 0, 0, 0, 0, 0],
            removed_mm_cells: [0, 384, 0, 0, 0, 0, 0, 0],
            reference_cell_area_m2: 0.000625,
            valid_count: 64,
            completed: false,
        };
        let mut accounting = VolumeAccounting::default();
        let mut ledger = Ledger::default();
        accounting
            .book(
                &mut ledger,
                1,
                &[crate::planet::excavation::VolumeDelta {
                    hex: field.hex,
                    cause: crate::session::types::Cause::Dev,
                    direct_mm_cells: field.removed_mm_cells,
                    auto_mm_cells: [0; 8],
                    hex_removed_mm_cells: field.removed_mm_cells,
                    initial_mm_cells: field.initial_mm_cells,
                    reference_cell_area_m2: field.reference_cell_area_m2,
                    completed: false,
                }],
                &values,
                &profile,
            )
            .unwrap()
            .unwrap();
        let volume = VolumeSave::from_store(profile, vec![field], &store, accounting, 1).unwrap();
        SaveSnapshot {
            balancing: values,
            states: vec![StateBlob {
                key: "runde".into(),
                data: postcard::to_stdvec(&RoundInfo { seed: 5 }).unwrap(),
            }],
            world: SavedWorld::Volume(volume),
        }
    }
    #[test]
    fn e232_v4_expected_field_count_uses_checked_profile_geometry() {
        let (values, settings) = Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut profile = settings.unwrap().freeze(crate::balancing::strata::WorldSeed(42), &values.welt).unwrap();
        let area = 4. * std::f64::consts::PI * profile.radius_m * profile.radius_m;
        assert_eq!(expected_hex_count(&profile), Ok(4_842));
        profile.hex_ziel_m2 = area / 99_004.49;
        assert_eq!(expected_hex_count(&profile), Ok(98_012));
        profile.hex_ziel_m2 = area / 99_800.;
        let error = expected_hex_count(&profile).unwrap_err();
        assert!(error.contains("weltprofil.hex_ziel_m2: ergibt 100002 geodätische Felder"), "{error}");
    }

    #[test]
    fn exact_parallel_generated_field_masses_equal_serial_and_reject_wrong_ledger() {
        use crate::game::home_base::HomeBase;
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let keys = grid.ids().step_by(97).take(48).collect::<Vec<_>>();
        assert_eq!(keys.len(), 48);
        let canceled = AtomicBool::new(true);
        assert!(
            generated_field_totals_cancellable(
                &grid,
                &profile,
                &volume.relief,
                &keys,
                4,
                Some(&canceled)
            )
            .is_err()
        );
        let parallel = generated_field_totals(&grid, &profile, &volume.relief, &keys, 4).unwrap();
        let serial = volume.strata.baseline(&grid, &volume.relief);
        for &hex in &keys {
            assert_eq!(
                parallel[&hex],
                serial.initial_field(hex),
                "exact integer mass and clipped cells of {:?}",
                hex
            );
        }
        assert!(
            generated_field_totals(&grid, &profile, &volume.relief, &[keys[0], keys[0]], 4)
                .is_err()
        );
        assert!(
            generated_field_totals(&grid, &profile, &volume.relief, &[HexId(u32::MAX)], 4).is_err()
        );
        let target = keys[7];
        let f = &parallel[&target];
        let ledger = FieldLedger {
            initial_mm_cells: f.mm_cells,
            removed_mm_cells: f.mm_cells,
            valid_count: f.cells,
            reference_cell_area_m2: grid.area_m2(target) / f.cells as f64,
            completed: true,
        };
        let baseline = GeneratedTotals {
            baseline: &serial,
            exact: parallel,
        };
        let mut good = ExcavationWorld::new(profile.abschluss_prozent).unwrap();
        good.install_field_ledger(&grid, &baseline, target, ledger.clone())
            .unwrap();
        // Internally consistent but forged serialized initial/paid mass
        // must still fail against the regenerated, independent denominator.
        let mut bad = ledger;
        bad.initial_mm_cells[0] += 1;
        bad.removed_mm_cells[0] += 1;
        let mut rejected = ExcavationWorld::new(profile.abschluss_prozent).unwrap();
        assert!(
            rejected
                .install_field_ledger(&grid, &baseline, target, bad)
                .is_err()
        );
        assert!(rejected.field(target).is_none());
    }

    #[test]
    fn v4_volume_dto_and_actual_e94_patch_roundtrip() {
        // Small *codec fixture* with an E94 test baseline; not a generated
        // world nor a claim that E97/E101 are already installed in the app.
        let snapshot = fixture();
        let body = encode_payload(&snapshot).unwrap();
        let decoded = decode_payload(&body).unwrap();
        let SavedWorld::Volume(a) = &snapshot.world else {
            panic!("mode")
        };
        let SavedWorld::Volume(b) = &decoded.world else {
            panic!("mode")
        };
        assert_eq!(a, b);
        assert_eq!(encode_payload(&decoded).unwrap(), body);
        let store = b.stage_tiles(|_| Ok([1; 64]), &Flat).unwrap();
        let key = PatchKey {
            hex: HexId(0),
            x: 0,
            y: 0,
        };
        assert_eq!(store.cell_at(key, 0, 0).unwrap().residual_heat_uj, 1234);
        assert_eq!(store.cell_at(key, 0, 0).unwrap().removed_mm, 6);
        assert_eq!(store.cell_at(key, 1, 0).unwrap(), DepthCell::UNCHANGED);
        assert!(b.stage_tiles(|_| Ok([0; 64]), &Flat).is_err());
    }
    #[test]
    fn v4_invalid_mode_profile_length_and_field_data_are_rejected() {
        let mut snapshot = fixture();
        let body = encode_payload(&snapshot).unwrap();
        for end in 0..body.len() {
            assert!(decode_payload(&body[..end]).is_err());
        }
        let mut bad = body.clone();
        bad[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_payload(&bad).is_err());
        let SavedWorld::Volume(v) = &mut snapshot.world else {
            panic!()
        };
        v.profile.seed.0 += 1;
        assert!(encode_payload(&snapshot).is_err());
        let mut snapshot = fixture();
        let SavedWorld::Volume(v) = &mut snapshot.world else {
            panic!()
        };
        v.fields[0].removed_mm_cells[1] = 6401;
        assert!(encode_payload(&snapshot).is_err());
        let mut snapshot = fixture();
        let SavedWorld::Volume(v) = &mut snapshot.world else {
            panic!()
        };
        v.fields[0].completed = true;
        assert!(encode_payload(&snapshot).is_err());
        // Change just the explicit serialized mode in a well-framed body.
        let mut invalid = body.clone();
        let meta_len = u32::from_le_bytes(invalid[4..8].try_into().unwrap()) as usize;
        let (mut meta, _): (Meta, _) =
            postcard::take_from_bytes(&invalid[HEADER..HEADER + meta_len]).unwrap();
        meta.mode = WorldMode::SurfaceLegacy;
        let rewritten = postcard::to_stdvec(&MetaRef {
            balancing: &meta.balancing,
            mode: meta.mode,
            volume: meta.volume.as_ref().map(|v| VolumeMetaRef {
                profile: &v.profile,
                accounting: &v.accounting,
                simulation_tick: v.simulation_tick,
            }),
            states: &meta.states,
        })
        .unwrap();
        assert_eq!(rewritten.len(), meta_len);
        invalid[HEADER..HEADER + meta_len].copy_from_slice(&rewritten);
        assert!(decode_payload(&invalid).is_err());
    }
}
