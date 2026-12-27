//! Adaptives Tiefenraster auf denselben Referenzzellen wie PatchBits.
//!
//! Die eingefrorene Baseline liefert unberührte Säulen zustandslos. Gespeichert
//! werden nur Abtrag (radiale Millimeter) und Wärme unterhalb eines Millimeters
//! Abtrag (Festkomma-Spielwärme je Zelle; E97 legt die Einheit fest). Ein vollständig abgetragener Bereich benötigt
//! weder seine ursprünglichen Schichten noch einen Eintrag je Zelle.
//!
//! Eine einheitliche Teilkachel darf ohne Rundung geteilt/vereinigt werden.
//! Gleicher Abtrag ist auch bei verschiedenem Ausgangsmaterial einheitlich:
//! Die Materialbilanz ergibt sich immer aus derselben Baseline je Zelle.
//! Die Kamera, Renderauflösung und Reihenfolge der Abfragen ändern nichts.

use super::patch::{CELLS_PER_M2, PATCH_CELLS, PatchBits, PatchKey};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::mem::size_of;
use std::sync::{
    Arc, Weak,
    atomic::{AtomicU64, Ordering},
};

/// Technisches Festkommaraster. Ein Zell-mm entspricht 1/(1600*1000) m³.
/// Das Feld kann seine echte Referenzfläche proportional zuordnen (E97).
pub const DEPTH_UNITS_PER_M: u32 = 1_000;
pub const MATERIAL_COUNT: usize = 8; // E93: Snow=0 ... Alien=7, nie umsortieren.
pub const MAX_LAYERS: usize = 32;
pub const PATCH_FORMAT: u8 = 1;
/// Worst case: ein Baum bis 64×64, alle 4096 Blätter 13 Byte,
/// 1365 innere Knoten je 1 Byte plus das Versionsbyte.
pub const MAX_PATCH_BYTES: usize = 1 + 1_365 + 4_096 * 13;

pub fn cell_mm_to_m3(n: u128) -> f64 {
    n as f64 / (CELLS_PER_M2 * f64::from(DEPTH_UNITS_PER_M))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer {
    /// Stabile E93-Material-ID (nicht von der TOML-Reihenfolge abhängig).
    pub material: u8,
    pub depth_mm: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    layers: Vec<Layer>,
    total: u32,
}

impl Column {
    /// Boden → Oberfläche; auch eine eisfreie Baseline ist erlaubt.
    pub fn new(layers: Vec<Layer>) -> Result<Self, DepthError> {
        if layers.len() > MAX_LAYERS {
            return Err(DepthError::Column("zu viele Schichten"));
        }
        let mut total = 0u32;
        for layer in &layers {
            if usize::from(layer.material) >= MATERIAL_COUNT || layer.depth_mm == 0 {
                return Err(DepthError::Column("ungültiges Material oder leere Schicht"));
            }
            total = total
                .checked_add(layer.depth_mm)
                .filter(|&n| n < u32::MAX)
                .ok_or(DepthError::Column(
                    "Säulendicke außerhalb des Tiefenrasters",
                ))?;
        }
        Ok(Self { layers, total })
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }
    pub fn total_depth_mm(&self) -> u32 {
        self.total
    }

    pub fn remaining_mm(&self, cell: DepthCell) -> u32 {
        self.total.saturating_sub(cell.removed_mm)
    }

    /// Die untersten verbleibenden Schichten, wieder Boden → Oberfläche.
    pub fn remaining_layers(&self, cell: DepthCell) -> Vec<Layer> {
        let mut left = self.remaining_mm(cell);
        self.layers
            .iter()
            .filter_map(|layer| {
                let depth_mm = left.min(layer.depth_mm);
                left -= depth_mm;
                (depth_mm != 0).then_some(Layer {
                    material: layer.material,
                    depth_mm,
                })
            })
            .collect()
    }

    /// Exakte verbleibende radial-mm nach Material für *eine* Referenzzelle.
    pub fn material_mm(&self, cell: DepthCell) -> [u64; MATERIAL_COUNT] {
        let mut out = [0; MATERIAL_COUNT];
        let mut left = self.remaining_mm(cell);
        for layer in &self.layers {
            let n = left.min(layer.depth_mm);
            out[usize::from(layer.material)] += u64::from(n);
            left -= n;
            if left == 0 {
                break;
            }
        }
        out
    }

    fn validate_cell(&self, cell: DepthCell) -> Result<(), DepthError> {
        if cell == DepthCell::FINISHED || cell == DepthCell::UNCHANGED {
            return Ok(());
        }
        if cell.removed_mm >= self.total {
            return Err(DepthError::Cell(
                "Abtrag erreicht/überschreitet Baseline: Abschlussmarker erforderlich",
            ));
        }
        Ok(())
    }

    fn normalize_edit(&self, prior: DepthCell, next: DepthCell) -> Result<DepthCell, DepthError> {
        self.validate_cell(prior)?;
        if next.removed_mm < prior.removed_mm {
            return Err(DepthError::Cell("Abtrag darf nicht rückwärts laufen"));
        }
        if next == DepthCell::UNCHANGED || next == DepthCell::FINISHED {
            return Ok(next);
        }
        if next.removed_mm > self.total {
            return Err(DepthError::Cell("Abtrag größer als Ausgangsdicke"));
        }
        if next.removed_mm == self.total {
            if next.residual_heat_uj != 0 {
                return Err(DepthError::Cell("wärmer Rest auf bereits eisfreiem Grund"));
            }
            return Ok(DepthCell::FINISHED);
        }
        Ok(next)
    }
}

/// Persistenter, feinster Zellenzustand; Restwärme *pro Zelle* und nicht je
/// Baumknoten. Der Abschlussmarker bedeutet die volle generierte Dicke.
/// Volume V1 interpretiert die historisch benannte Restwärme als effektiven
/// Festkommazähler (1/1_000_000 Mikro-SWE), nicht physikalische Joule; siehe E97.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DepthCell {
    pub removed_mm: u32,
    pub residual_heat_uj: u64,
}

impl DepthCell {
    pub const UNCHANGED: Self = Self {
        removed_mm: 0,
        residual_heat_uj: 0,
    };
    pub const FINISHED: Self = Self {
        removed_mm: u32::MAX,
        residual_heat_uj: 0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    /// Koordinaten innerhalb der 64×64-Kachel, nicht globale Zellkoordinaten.
    pub x: u8,
    pub y: u8,
    /// Kantenlänge in Zellen (Zweierpotenz).
    pub size: u8,
}

impl Region {
    pub const ROOT: Self = Self {
        x: 0,
        y: 0,
        size: PATCH_CELLS as u8,
    };

    pub fn cells(self) -> u32 {
        u32::from(self.size).pow(2)
    }

    /// NW, NE, SW, SE; die Reihenfolge ist Teil des Kachelformats.
    fn child(self, i: usize) -> Self {
        let n = self.size / 2;
        Self {
            x: self.x + (i % 2) as u8 * n,
            y: self.y + (i / 2) as u8 * n,
            size: n,
        }
    }

    pub fn global_xy(self, key: PatchKey) -> (i32, i32) {
        (
            i32::from(key.x) * PATCH_CELLS as i32 + i32::from(self.x),
            i32::from(key.y) * PATCH_CELLS as i32 + i32::from(self.y),
        )
    }

    fn mask_class(self, mask: &PatchBits) -> Coverage {
        let span = if self.size == 64 {
            u64::MAX
        } else {
            ((1u64 << self.size) - 1) << self.x
        };
        let mut any = false;
        let mut all = true;
        for &row in &mask[usize::from(self.y)..usize::from(self.y + self.size)] {
            let selected = row & span;
            any |= selected != 0;
            all &= selected == span;
            if any && !all {
                return Coverage::Partial;
            }
        }
        if all {
            Coverage::Full
        } else if any {
            Coverage::Partial
        } else {
            Coverage::None
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coverage {
    None,
    Partial,
    Full,
}

/// Die Baseline hat nur unveränderliche, aus dem Weltprofil erzeugte Daten.
/// uniform() darf ausschließlich dann Some liefern, wenn *jede* Zelle des
/// angegebenen Quadrats exakt dieselbe quantisierte Säule liefert. Eine
/// statistische Näherung oder Stichprobe würde die Materialbilanz verletzen.
/// Ohne diesen Nachweis bleibt die Zellenabfrage die exakte Rückfalloption.
pub trait Baseline {
    fn column(&self, key: PatchKey, x: u8, y: u8) -> Column;
    fn uniform(&self, _key: PatchKey, _region: Region) -> Option<Column> {
        None
    }
    /// Optional generator-specific exact integration of all valid cells of
    /// one hex. The consumer must check the count against Rows::of_hex.
    /// No sampled/estimated mass or per-world allocation; default falls
    /// back to the same patch mask integration used by edit_mask.
    fn initial_field_totals(
        &self,
        _hex: crate::session::types::HexId,
    ) -> Option<(u64, [u128; MATERIAL_COUNT])> {
        None
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnTotals {
    pub cells: u32,
    /// Zellenzahl × radial-mm, exakt und groß genug für ganze Welten.
    pub initial_mm_cells: [u128; MATERIAL_COUNT],
    pub remaining_mm_cells: [u128; MATERIAL_COUNT],
    pub residual_heat_uj: u128,
}

impl ColumnTotals {
    fn add(&mut self, baseline: &Column, cell: DepthCell, count: u32) -> [u64; MATERIAL_COUNT] {
        self.cells += count;
        let n = u128::from(count);
        let remaining_mm = baseline.material_mm(cell);
        for (i, (initial, remaining)) in baseline
            .material_mm(DepthCell::UNCHANGED)
            .into_iter()
            .zip(remaining_mm)
            .enumerate()
        {
            self.initial_mm_cells[i] += n * u128::from(initial);
            self.remaining_mm_cells[i] += n * u128::from(remaining);
        }
        self.residual_heat_uj += n * u128::from(cell.residual_heat_uj);
        remaining_mm
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditSummary {
    pub before: ColumnTotals,
    pub after: ColumnTotals,
    pub changed_cells: u32,
    /// A genuinely removed cell per material, for presentation only.
    /// A residual-energy change without removal never records a sample.
    pub representative_removed: [Option<(u8, u8)>; MATERIAL_COUNT],
}

impl EditSummary {
    pub fn removed_mm_cells(&self) -> [u128; MATERIAL_COUNT] {
        std::array::from_fn(|i| {
            self.before.remaining_mm_cells[i] - self.after.remaining_mm_cells[i]
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DepthError {
    Column(&'static str),
    Cell(&'static str),
    Payload(&'static str),
    Coordinates,
}
impl fmt::Display for DepthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Column(s) => write!(f, "Tiefensäule: {s}"),
            Self::Cell(s) => write!(f, "Tiefenzelle: {s}"),
            Self::Payload(s) => write!(f, "Tiefenkachel: {s}"),
            Self::Coordinates => write!(f, "Tiefenzelle außerhalb 64×64"),
        }
    }
}
impl std::error::Error for DepthError {}

/// Copy-on-write sichert eine Kacheltransaktion bei einem ungültigen Edit.
/// Nur homogene Kinder werden zusammengeführt, niemals Durchschnittswerte.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Uniform(DepthCell),
    Split(Arc<[Node; 4]>),
}
const UNCHANGED: Node = Node::Uniform(DepthCell::UNCHANGED);

impl Node {
    fn children(&mut self) -> &mut [Node; 4] {
        if let Self::Uniform(c) = self {
            *self = Self::Split(Arc::new(std::array::from_fn(|_| Node::Uniform(*c))));
        }
        match self {
            Self::Split(children) => Arc::make_mut(children),
            _ => unreachable!(),
        }
    }

    fn compact(&mut self) {
        if let Self::Split(children) = self {
            if let Node::Uniform(cell) = children[0] {
                if children.iter().all(|node| *node == Node::Uniform(cell)) {
                    *self = Self::Uniform(cell);
                }
            }
        }
    }

    fn get(&self, region: Region, x: u8, y: u8) -> DepthCell {
        match self {
            Self::Uniform(c) => *c,
            Self::Split(children) => {
                let half = region.size / 2;
                let i = usize::from(x >= region.x + half) + 2 * usize::from(y >= region.y + half);
                children[i].get(region.child(i), x, y)
            }
        }
    }

    fn edit(
        &mut self,
        key: PatchKey,
        r: Region,
        mask: &PatchBits,
        baseline: &impl Baseline,
        f: &mut impl FnMut(&Column, DepthCell, u32) -> DepthCell,
        report: &mut EditSummary,
    ) -> Result<(), DepthError> {
        let coverage = r.mask_class(mask);
        if coverage == Coverage::None {
            return Ok(());
        }
        if coverage == Coverage::Full {
            if let Self::Uniform(old) = self {
                let column = if r.size == 1 {
                    Some(baseline.column(key, r.x, r.y))
                } else {
                    baseline.uniform(key, r)
                };
                if let Some(column) = column {
                    let before = *old;
                    column.validate_cell(before)?;
                    let after = column.normalize_edit(before, f(&column, before, r.cells()))?;
                    let before_mm = report.before.add(&column, before, r.cells());
                    let after_mm = report.after.add(&column, after, r.cells());
                    if after != before {
                        report.changed_cells += r.cells();
                        // The fully covered homogeneous Region guarantees this
                        // center cell actually lost the same material; no mask
                        // re-rasterization or guessed hit position.
                        if before.removed_mm != after.removed_mm {
                            for i in 0..MATERIAL_COUNT {
                                if before_mm[i] > after_mm[i]
                                    && report.representative_removed[i].is_none()
                                {
                                    report.representative_removed[i] =
                                        Some((r.x + r.size / 2, r.y + r.size / 2));
                                }
                            }
                        }
                    }
                    *old = after;
                    return Ok(());
                }
            }
        }
        debug_assert!(r.size > 1, "Blatt oder Vollabdeckung wurde oben behandelt");
        for (i, child) in self.children().iter_mut().enumerate() {
            child.edit(key, r.child(i), mask, baseline, f, report)?;
        }
        self.compact();
        Ok(())
    }

    fn measure(
        &self,
        key: PatchKey,
        r: Region,
        mask: &PatchBits,
        baseline: &impl Baseline,
        totals: &mut ColumnTotals,
    ) -> Result<(), DepthError> {
        let coverage = r.mask_class(mask);
        if coverage == Coverage::None {
            return Ok(());
        }
        if coverage == Coverage::Full {
            if let Self::Uniform(c) = self {
                let column = if r.size == 1 {
                    Some(baseline.column(key, r.x, r.y))
                } else {
                    baseline.uniform(key, r)
                };
                if let Some(column) = column {
                    column.validate_cell(*c)?;
                    totals.add(&column, *c, r.cells());
                    return Ok(());
                }
            }
        }
        debug_assert!(r.size > 1);
        for i in 0..4 {
            match self {
                Self::Uniform(_) => self.measure(key, r.child(i), mask, baseline, totals)?,
                Self::Split(children) => {
                    children[i].measure(key, r.child(i), mask, baseline, totals)?
                }
            }
        }
        Ok(())
    }

    /// Versionspräfix außen. 0=unverändert, 1=fertig, 2=Zellzustand, 3=Kinder.
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Uniform(DepthCell::UNCHANGED) => out.push(0),
            Self::Uniform(DepthCell::FINISHED) => out.push(1),
            Self::Uniform(c) => {
                out.push(2);
                out.extend(c.removed_mm.to_le_bytes());
                out.extend(c.residual_heat_uj.to_le_bytes());
            }
            Self::Split(children) => {
                out.push(3);
                for child in children.iter() {
                    child.encode(out);
                }
            }
        }
    }

    /// Maximale Rekursionstiefe ist 6, unabhängig von feindlichen Daten.
    fn decode(input: &mut &[u8], size: u8) -> Result<Self, DepthError> {
        match take::<1>(input)?[0] {
            0 => Ok(UNCHANGED),
            1 => Ok(Self::Uniform(DepthCell::FINISHED)),
            2 => {
                let c = DepthCell {
                    removed_mm: u32::from_le_bytes(take(input)?),
                    residual_heat_uj: u64::from_le_bytes(take(input)?),
                };
                if c == DepthCell::UNCHANGED || c.removed_mm == u32::MAX {
                    return Err(DepthError::Payload(
                        "nicht kanonischer Zellzustand/Abschlussmarker",
                    ));
                }
                Ok(Self::Uniform(c))
            }
            3 if size > 1 => {
                let size = size / 2;
                let children = [
                    Self::decode(input, size)?,
                    Self::decode(input, size)?,
                    Self::decode(input, size)?,
                    Self::decode(input, size)?,
                ];
                if matches!(children[0], Node::Uniform(c) if children.iter().all(|n| *n == Node::Uniform(c)))
                {
                    return Err(DepthError::Payload("nicht verdichtete einheitliche Kinder"));
                }
                Ok(Self::Split(Arc::new(children)))
            }
            _ => Err(DepthError::Payload(
                "ungültiger Knotentyp oder Unterteilung unter Zellgröße",
            )),
        }
    }

    fn allocated_bytes(&self) -> usize {
        match self {
            Self::Uniform(_) => 0,
            Self::Split(children) => {
                size_of::<[Node; 4]>()
                    + 2 * size_of::<usize>()
                    + children.iter().map(Node::allocated_bytes).sum::<usize>()
            }
        }
    }

    fn nodes(&self) -> usize {
        match self {
            Self::Uniform(_) => 1,
            Self::Split(children) => 1 + children.iter().map(Node::nodes).sum::<usize>(),
        }
    }
}

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], DepthError> {
    let (a, b) = input
        .split_at_checked(N)
        .ok_or(DepthError::Payload("abgeschnitten"))?;
    *input = b;
    Ok(a.try_into().expect("Längenprüfung"))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoreStats {
    pub patches: usize,
    pub tree_nodes: usize,
    /// Wurzelobjekt, Map-Einträge (Schlüssel/Wert), Arc-Header und Baumdaten.
    /// Konservative *Nutzdatenuntergrenze*, ohne BTree-Kapazitäts-/Allocator-
    /// Overhead; schließt die externe Baseline, temporäre Daten und Ränder aus.
    pub owned_payload_bytes: usize,
}

/// Opaque COW checkpoint for a single touched patch, restoring its actual
/// prior state and dirty bit on a failed enclosing authoritative tick.
pub struct PatchCheckpoint {
    key: PatchKey,
    root: Option<Node>,
    dirty: bool,
}

/// Ephemeral identity of a real immutable COW geometry root. Weak keeps the
/// allocation identity unique until the cache stamp expires without retaining
/// its old subtree contents. A uniform cell's residual heat is not geometry.
#[derive(Clone, Debug)]
pub(crate) struct GeometryPatchStamp(GeometryRootIdentity);
#[derive(Clone, Debug)]
enum GeometryRootIdentity {
    Uniform(u32),
    Split(Weak<[Node; 4]>),
}
static NEXT_GEOMETRY_STORE: AtomicU64 = AtomicU64::new(1);
pub struct DepthStore {
    patches: BTreeMap<PatchKey, Node>,
    dirty: BTreeSet<PatchKey>,
    // Runtime-only cache guard, absent from every patch byte, save, wire and
    // exact material/accounting value. Store replacement cannot alias it.
    geometry_store: u64,
    geometry_revision: u64,
}
impl Default for DepthStore {
    fn default() -> Self {
        let geometry_store = NEXT_GEOMETRY_STORE
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .unwrap_or(0);
        Self {
            patches: BTreeMap::new(),
            dirty: BTreeSet::new(),
            geometry_store,
            geometry_revision: 0,
        }
    }
}

impl DepthStore {
    pub fn new() -> Self {
        Self::default()
    }
    pub(crate) fn geometry_generation(&self) -> Option<(u64, u64)> {
        (self.geometry_store != 0 && self.geometry_revision != u64::MAX)
            .then_some((self.geometry_store, self.geometry_revision))
    }
    fn bump_geometry_generation(&mut self) {
        self.geometry_revision = self.geometry_revision.saturating_add(1);
    }
    pub(crate) fn geometry_stamp(&self, key: PatchKey) -> GeometryPatchStamp {
        GeometryPatchStamp(match self.patches.get(&key).unwrap_or(&UNCHANGED) {
            Node::Uniform(c) => GeometryRootIdentity::Uniform(c.removed_mm),
            Node::Split(nodes) => GeometryRootIdentity::Split(Arc::downgrade(nodes)),
        })
    }
    pub(crate) fn matches_geometry_stamp(&self, key: PatchKey, stamp: &GeometryPatchStamp) -> bool {
        match (&stamp.0, self.patches.get(&key).unwrap_or(&UNCHANGED)) {
            (GeometryRootIdentity::Uniform(a), Node::Uniform(b)) => *a == b.removed_mm,
            (GeometryRootIdentity::Split(a), Node::Split(b)) => a.as_ptr() == Arc::as_ptr(b),
            _ => false,
        }
    }

    /// Read-only sparse membership: unchanged fine render patches should
    /// not consume the bounded partial-water owner budget.
    pub fn patch_has_changes(&self, key: PatchKey) -> bool {
        self.patches.contains_key(&key)
    }

    /// Exact existing root marker, no allocation, baseline generation or
    /// traversal. An interior completely removed patch needs no fine wall
    /// budget; clipped or mixed patches deliberately return false.
    pub fn patch_is_fully_finished(&self, key: PatchKey) -> bool {
        matches!(
            self.patches.get(&key),
            Some(Node::Uniform(DepthCell::FINISHED))
        )
    }

    pub fn cell_at(&self, key: PatchKey, x: u8, y: u8) -> Result<DepthCell, DepthError> {
        if usize::from(x) >= PATCH_CELLS || usize::from(y) >= PATCH_CELLS {
            return Err(DepthError::Coordinates);
        }
        Ok(self
            .patches
            .get(&key)
            .unwrap_or(&UNCHANGED)
            .get(Region::ROOT, x, y))
    }

    pub fn sample_column(
        &self,
        key: PatchKey,
        x: u8,
        y: u8,
        baseline: &impl Baseline,
    ) -> Result<(Column, DepthCell), DepthError> {
        let cell = self.cell_at(key, x, y)?;
        let column = baseline.column(key, x, y);
        column.validate_cell(cell)?;
        Ok((column, cell))
    }

    /// Für gültige Rasterbits eines Felds. Der Callback bestimmt genau den
    /// selben *pro Zelle* geltenden Folgezustand für count identische Zellen,
    /// nicht die Wärme eines ganzen Knotens. Er darf keine Zufallsziehung,
    /// Zeitmessung oder aufrufabhängige Energiestreuung enthalten. Ungleich
    /// zugeteilte Zellenergie zuvor in separate Masken aufteilen (E97).
    /// Ein Fehler lässt die gesamte ursprüngliche Kachel und Dirtyliste intakt.
    /// Keine fremden Zustandsmutationen im Callback (auch bei Fehleraufrufen).
    pub fn edit_mask(
        &mut self,
        key: PatchKey,
        mask: &PatchBits,
        baseline: &impl Baseline,
        mut f: impl FnMut(&Column, DepthCell, u32) -> DepthCell,
    ) -> Result<EditSummary, DepthError> {
        let mut report = EditSummary::default();
        let mut root = self.patches.get(&key).unwrap_or(&UNCHANGED).clone();
        root.edit(key, Region::ROOT, mask, baseline, &mut f, &mut report)?;
        if report.changed_cells != 0 {
            self.set_root(key, root);
            self.dirty.insert(key);
        }
        Ok(report)
    }

    /// Exakte Bilanz einer beliebigen bereits nach Feldgrenze beschnittenen
    /// Maske. Auch unberührte Zellen werden direkt aus der Baseline gezählt.
    pub fn measure_mask(
        &self,
        key: PatchKey,
        mask: &PatchBits,
        baseline: &impl Baseline,
    ) -> Result<ColumnTotals, DepthError> {
        let mut out = ColumnTotals::default();
        self.patches.get(&key).unwrap_or(&UNCHANGED).measure(
            key,
            Region::ROOT,
            mask,
            baseline,
            &mut out,
        )?;
        Ok(out)
    }

    fn set_root(&mut self, key: PatchKey, root: Node) {
        self.bump_geometry_generation();
        if root == UNCHANGED {
            self.patches.remove(&key);
        } else {
            self.patches.insert(key, root);
        }
    }

    pub fn checkpoint_patch(&self, key: PatchKey) -> PatchCheckpoint {
        PatchCheckpoint {
            key,
            root: self.patches.get(&key).cloned(),
            dirty: self.dirty.contains(&key),
        }
    }

    pub fn restore_patch(&mut self, checkpoint: PatchCheckpoint) {
        self.bump_geometry_generation();
        let PatchCheckpoint { key, root, dirty } = checkpoint;
        match root {
            Some(root) => {
                self.patches.insert(key, root);
            }
            None => {
                self.patches.remove(&key);
            }
        }
        if dirty {
            self.dirty.insert(key);
        } else {
            self.dirty.remove(&key);
        }
    }

    /// Keine Allokation pro Weltkachel, nur Iterator über veränderte Kacheln.
    pub fn changed_keys(&self) -> impl Iterator<Item = PatchKey> + '_ {
        self.patches.keys().copied()
    }

    pub fn changed_keys_in_hex(
        &self,
        hex: crate::session::types::HexId,
    ) -> impl Iterator<Item = PatchKey> + '_ {
        let lo = PatchKey {
            hex,
            x: i16::MIN,
            y: i16::MIN,
        };
        let hi = PatchKey {
            hex,
            x: i16::MAX,
            y: i16::MAX,
        };
        self.patches.range(lo..=hi).map(|(key, _)| *key)
    }

    /// Exakte veränderte Teilquadrate für E98 (kein Baseline-Scan).
    /// NW/NE/SW/SE, nicht überlappend; leer bei gelöschter Kachel.
    pub fn visit_changed_regions(&self, key: PatchKey, mut f: impl FnMut(Region, DepthCell)) {
        if let Some(root) = self.patches.get(&key) {
            visit_changed(root, Region::ROOT, &mut f);
        }
    }

    /// Dirtykeys in stabiler lexikografischer Reihenfolge; eine Änderung
    /// mehrmals im selben Tick erzeugt genau eine Kachelnachricht.
    pub fn take_dirty(&mut self) -> Vec<PatchKey> {
        std::mem::take(&mut self.dirty).into_iter().collect()
    }

    /// Kanonische Bytes, unabhängig von Edit-/Abfragefolge. [Version,0]
    /// bedeutet unverändert/zur Baseline zurück; auch als Löschdelta nutzbar.
    pub fn snapshot_patch(&self, key: PatchKey) -> Vec<u8> {
        let mut out = vec![PATCH_FORMAT];
        self.patches
            .get(&key)
            .unwrap_or(&UNCHANGED)
            .encode(&mut out);
        out
    }

    fn decode_patch(bytes: &[u8]) -> Result<Node, DepthError> {
        if bytes.len() < 2 || bytes.len() > MAX_PATCH_BYTES || bytes[0] != PATCH_FORMAT {
            return Err(DepthError::Payload("ungültige Größe oder Version"));
        }
        let mut tail = &bytes[1..];
        let root = Node::decode(&mut tail, PATCH_CELLS as u8)?;
        if !tail.is_empty() {
            return Err(DepthError::Payload("überzählige Bytes"));
        }
        Ok(root)
    }

    /// Für E102/103: *vor* Einbau fremder Daten mit Baseline und gültiger
    /// Hexmaske prüfen. Jede veränderte Zelle außerhalb des Hexrasters ist
    /// verboten, selbst wenn die Ausgangssäule dort sonst erzeugbar wäre.
    pub fn validate_patch(
        key: PatchKey,
        bytes: &[u8],
        valid: &PatchBits,
        baseline: &impl Baseline,
    ) -> Result<(), DepthError> {
        let root = Self::decode_patch(bytes)?;
        let outside = valid.map(|row| !row);
        if any_modified(&root, Region::ROOT, &outside) {
            return Err(DepthError::Payload(
                "Zustand außerhalb des zugehörigen Feldrasters",
            ));
        }
        validate_modified(&root, Region::ROOT, key, baseline)
    }

    /// Nur strukturelle Prüfung. E102/103 validiert außerdem Schlüssel/Raster,
    /// Generatorprofil und Baseline (validate_patch). Installation aus einem
    /// geprüften Snapshot triggert keine Host-Änderungsmeldung.
    pub fn install_patch(&mut self, key: PatchKey, bytes: &[u8]) -> Result<(), DepthError> {
        let root = Self::decode_patch(bytes)?;
        self.set_root(key, root);
        self.dirty.remove(&key);
        Ok(())
    }

    /// Nach atomarem, bereits bilanziertem Feldabschluss darf E97 die
    /// Einzelkacheln freigeben. Abschlussmarker auf Feldebene gehört zum
    /// E97-Ledger und wird zusammen mit diesen Tombstones übertragen.
    pub fn forget_patch(&mut self, key: PatchKey) {
        if self.patches.remove(&key).is_some() {
            self.bump_geometry_generation();
            self.dirty.insert(key);
        }
    }

    pub fn stats(&self) -> StoreStats {
        StoreStats {
            patches: self.patches.len(),
            tree_nodes: self.patches.values().map(Node::nodes).sum(),
            owned_payload_bytes: size_of::<Self>()
                + self.patches.len() * size_of::<(PatchKey, Node)>()
                + self.dirty.len() * size_of::<PatchKey>()
                + self
                    .patches
                    .values()
                    .map(Node::allocated_bytes)
                    .sum::<usize>(),
        }
    }
}

fn any_modified(node: &Node, r: Region, mask: &PatchBits) -> bool {
    if r.mask_class(mask) == Coverage::None {
        return false;
    }
    match node {
        Node::Uniform(c) => *c != DepthCell::UNCHANGED,
        Node::Split(children) => children
            .iter()
            .enumerate()
            .any(|(i, n)| any_modified(n, r.child(i), mask)),
    }
}

fn visit_changed(node: &Node, r: Region, f: &mut impl FnMut(Region, DepthCell)) {
    match node {
        Node::Uniform(c) => {
            if *c != DepthCell::UNCHANGED {
                f(r, *c);
            }
        }
        Node::Split(children) => {
            for (i, n) in children.iter().enumerate() {
                visit_changed(n, r.child(i), f);
            }
        }
    }
}

fn validate_modified(
    node: &Node,
    r: Region,
    key: PatchKey,
    baseline: &impl Baseline,
) -> Result<(), DepthError> {
    match node {
        Node::Uniform(DepthCell::UNCHANGED | DepthCell::FINISHED) => Ok(()),
        Node::Uniform(c) => {
            let column = if r.size == 1 {
                Some(baseline.column(key, r.x, r.y))
            } else {
                baseline.uniform(key, r)
            };
            if let Some(column) = column {
                column.validate_cell(*c)
            } else {
                for i in 0..4 {
                    validate_modified(node, r.child(i), key, baseline)?;
                }
                Ok(())
            }
        }
        Node::Split(children) => {
            for (i, child) in children.iter().enumerate() {
                validate_modified(child, r.child(i), key, baseline)?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::types::HexId;

    const FULL: PatchBits = [u64::MAX; PATCH_CELLS];
    const KEY: PatchKey = PatchKey {
        hex: HexId(12),
        x: -1,
        y: 1,
    };

    fn rect(x: u8, y: u8, w: u8, h: u8) -> PatchBits {
        let span = if w == 64 {
            u64::MAX
        } else {
            ((1u64 << w) - 1) << x
        };
        let mut b = [0; PATCH_CELLS];
        for row in &mut b[usize::from(y)..usize::from(y + h)] {
            *row = span;
        }
        b
    }

    struct Flat;
    impl Baseline for Flat {
        fn column(&self, _: PatchKey, _: u8, _: u8) -> Column {
            Column::new(vec![
                Layer {
                    material: 1,
                    depth_mm: 1000,
                },
                Layer {
                    material: 0,
                    depth_mm: 20,
                },
            ])
            .unwrap()
        }
        fn uniform(&self, key: PatchKey, r: Region) -> Option<Column> {
            Some(self.column(key, r.x, r.y))
        }
    }

    struct Mixed;
    impl Baseline for Mixed {
        fn column(&self, _: PatchKey, x: u8, y: u8) -> Column {
            Column::new(vec![
                Layer {
                    material: 3 + ((x + y) % 4),
                    depth_mm: 40 + u32::from(x),
                },
                Layer {
                    material: 0,
                    depth_mm: 5 + u32::from(y % 3),
                },
            ])
            .unwrap()
        }
    }

    fn set(n: u32, residual: u64) -> DepthCell {
        DepthCell {
            removed_mm: n,
            residual_heat_uj: residual,
        }
    }

    #[test]
    fn e227_r9_geometry_stamps_real_cow_edit_rollback_install_and_store_replacement() {
        let mut d = DepthStore::new();
        let fresh = d.geometry_stamp(KEY);
        let generation = d.geometry_generation();
        let neighbor = PatchKey {
            x: KEY.x + 1,
            ..KEY
        };
        let other = d.geometry_stamp(neighbor);
        let mask = rect(9, 8, 1, 1);
        d.edit_mask(KEY, &mask, &Flat, |_, _, _| DepthCell {
            removed_mm: 10,
            residual_heat_uj: 0,
        })
        .unwrap();
        assert_ne!(d.geometry_generation(), generation);
        assert!(!d.matches_geometry_stamp(KEY, &fresh));
        assert!(d.matches_geometry_stamp(neighbor, &other));
        let first = d.geometry_stamp(KEY);
        let cp = d.checkpoint_patch(KEY);
        let bytes = d.snapshot_patch(KEY);
        d.edit_mask(KEY, &mask, &Flat, |_, _, _| DepthCell {
            removed_mm: 20,
            residual_heat_uj: 0,
        })
        .unwrap();
        assert!(!d.matches_geometry_stamp(KEY, &first));
        let newer = d.geometry_stamp(KEY);
        d.restore_patch(cp);
        assert!(d.matches_geometry_stamp(KEY, &first));
        assert!(!d.matches_geometry_stamp(KEY, &newer));
        assert_eq!(d.snapshot_patch(KEY), bytes);
        d.install_patch(KEY, &bytes).unwrap();
        assert!(!d.matches_geometry_stamp(KEY, &first)); // new Arc, conservative rederive
        d.forget_patch(KEY);
        assert!(d.matches_geometry_stamp(KEY, &fresh));
        let replacement = DepthStore::new();
        assert_ne!(
            d.geometry_generation().unwrap().0,
            replacement.geometry_generation().unwrap().0
        );
    }
    #[test]
    fn exact_split_and_remerge_with_residual_and_material_boundary() {
        let mut store = DepthStore::new();
        let initial = store.measure_mask(KEY, &FULL, &Flat).unwrap();
        assert_eq!(initial.cells, 4096);
        assert_eq!(initial.initial_mm_cells[0], 4096 * 20);
        assert_eq!(initial.initial_mm_cells[1], 4096 * 1000);
        let all = store
            .edit_mask(KEY, &FULL, &Flat, |_, _, n| {
                assert_eq!(n, 4096);
                set(10, 17)
            })
            .unwrap();
        assert_eq!(all.removed_mm_cells(), [4096 * 10, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(store.stats().tree_nodes, 1);
        assert_eq!(store.take_dirty(), vec![KEY]);

        let one = rect(19, 41, 1, 1);
        let r = store
            .edit_mask(KEY, &one, &Flat, |_, c, n| {
                assert_eq!(n, 1);
                assert_eq!(c, set(10, 17));
                set(30, 29)
            })
            .unwrap();
        assert_eq!(r.removed_mm_cells(), [10, 10, 0, 0, 0, 0, 0, 0]);
        assert_eq!(store.cell_at(KEY, 19, 40).unwrap(), set(10, 17));
        assert_eq!(store.stats().tree_nodes, 25);
        let mut represented = 0;
        let mut heat = 0;
        store.visit_changed_regions(KEY, |region, cell| {
            represented += region.cells();
            heat += u128::from(region.cells()) * u128::from(cell.residual_heat_uj);
        });
        assert_eq!(represented, 4096);
        assert_eq!(heat, 4095 * 17 + 29);
        let measured = store.measure_mask(KEY, &FULL, &Flat).unwrap();
        assert_eq!(measured.remaining_mm_cells[0], 4095 * 10);
        assert_eq!(measured.remaining_mm_cells[1], 4096 * 1000 - 10);
        assert_eq!(measured.residual_heat_uj, 4095 * 17 + 29);

        let other = one.map(|row| !row);
        let r = store
            .edit_mask(KEY, &other, &Flat, |_, old, _| {
                assert_eq!(old, set(10, 17));
                set(30, 29)
            })
            .unwrap();
        assert_eq!(r.changed_cells, 4095);
        assert_eq!(store.stats().tree_nodes, 1);
        assert_eq!(store.take_dirty(), vec![KEY]);
        let compact = store.snapshot_patch(KEY);
        assert_eq!(compact.len(), 14);
        assert_eq!(
            store
                .measure_mask(KEY, &FULL, &Flat)
                .unwrap()
                .residual_heat_uj,
            4096 * 29
        );

        // Gleiches Ergebnis ohne Teilung, exakt gleiche Bytes.
        let mut direct = DepthStore::new();
        direct
            .edit_mask(KEY, &FULL, &Flat, |_, _, _| set(30, 29))
            .unwrap();
        assert_eq!(direct.snapshot_patch(KEY), compact);
        assert_eq!(
            direct.measure_mask(KEY, &FULL, &Flat),
            store.measure_mask(KEY, &FULL, &Flat)
        );

        // Abschluss bleibt kompakt, auch nach erneutem Messen/Laden.
        store
            .edit_mask(KEY, &FULL, &Flat, |_, _, _| set(1020, 0))
            .unwrap();
        assert_eq!(store.snapshot_patch(KEY), [PATCH_FORMAT, 1]);
        assert_eq!(store.stats().tree_nodes, 1);
        assert_eq!(
            store
                .measure_mask(KEY, &FULL, &Flat)
                .unwrap()
                .remaining_mm_cells,
            [0; MATERIAL_COUNT]
        );
        assert_eq!(
            store.sample_column(KEY, 5, 5, &Flat).unwrap().1,
            DepthCell::FINISHED
        );
    }

    #[test]
    fn varied_baseline_keeps_exact_material_when_equal_deltas_merge() {
        let mut store = DepthStore::new();
        let first = store.measure_mask(KEY, &FULL, &Mixed).unwrap();
        let report = store
            .edit_mask(KEY, &FULL, &Mixed, |_, _, n| {
                assert_eq!(n, 1); // Kein fingierter Uniform-Nachweis.
                set(7, 42)
            })
            .unwrap();
        let later = store.measure_mask(KEY, &FULL, &Mixed).unwrap();
        assert_eq!(report.before, first);
        assert_eq!(report.after, later);
        for (i, sample) in report.representative_removed.iter().enumerate() {
            if let Some((x, y)) = sample {
                let (column, cell) = store.sample_column(KEY, *x, *y, &Mixed).unwrap();
                assert!(column.material_mm(DepthCell::UNCHANGED)[i] > column.material_mm(cell)[i]);
            } else {
                assert_eq!(report.removed_mm_cells()[i], 0);
            }
        }

        assert_eq!(
            report.removed_mm_cells().into_iter().sum::<u128>(),
            4096 * 7
        );
        assert_eq!(later.residual_heat_uj, 4096 * 42);
        assert_eq!(store.stats().tree_nodes, 1); // verschiedene Materialschichten, gleicher Abtrag
        let mut oracle = [0u128; MATERIAL_COUNT];
        for y in 0..64 {
            for x in 0..64 {
                let (column, cell) = store.sample_column(KEY, x, y, &Mixed).unwrap();
                for (i, mm) in column.material_mm(cell).into_iter().enumerate() {
                    oracle[i] += u128::from(mm);
                }
                assert_eq!(
                    column
                        .remaining_layers(cell)
                        .iter()
                        .map(|l| l.depth_mm)
                        .sum::<u32>(),
                    column.remaining_mm(cell)
                );
            }
        }
        assert_eq!(oracle, later.remaining_mm_cells);
        let r = store
            .edit_mask(KEY, &FULL, &Mixed, |_, _, _| DepthCell::FINISHED)
            .unwrap();
        assert_eq!(r.removed_mm_cells(), oracle);
        assert_eq!(store.snapshot_patch(KEY), [PATCH_FORMAT, 1]);
    }

    #[test]
    fn no_world_allocation_breath_residual_and_dirty_tombstone() {
        let mut store = DepthStore::new();
        let empty = store.stats();
        assert_eq!(empty.patches, 0);
        let breath = rect(31, 31, 4, 4); // 0,01m², absichtlich über Teilkachelgrenzen.
        let one_pulse = 19; // reine Speichertest-Energie, kein Balancingwert.
        for _ in 0..4 {
            let r = store
                .edit_mask(KEY, &breath, &Flat, |_, c, _| {
                    set(c.removed_mm, c.residual_heat_uj + one_pulse)
                })
                .unwrap();
            assert_eq!(r.removed_mm_cells(), [0; MATERIAL_COUNT]);
            assert!(r.representative_removed.iter().all(Option::is_none));
            assert_eq!(r.changed_cells, 16);
        }
        let r = store
            .edit_mask(KEY, &breath, &Flat, |_, c, _| {
                let energy = c.residual_heat_uj + one_pulse;
                set(c.removed_mm + (energy / 90) as u32, energy % 90)
            })
            .unwrap();
        assert_eq!(r.removed_mm_cells(), [16, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(r.after.residual_heat_uj, 16 * 5);
        assert_eq!(store.take_dirty(), vec![KEY]);
        let unchanged = store.edit_mask(KEY, &breath, &Flat, |_, c, _| c).unwrap();
        assert_eq!(unchanged.changed_cells, 0);
        assert!(store.take_dirty().is_empty());
        store.forget_patch(KEY);
        assert_eq!(store.take_dirty(), vec![KEY]);
        assert_eq!(store.snapshot_patch(KEY), [PATCH_FORMAT, 0]);
        assert_eq!(store.stats(), empty);
        assert_eq!(
            Region::ROOT.global_xy(PatchKey {
                x: i16::MIN,
                y: i16::MAX,
                ..KEY
            }),
            (-2_097_152, 2_097_088)
        );
    }

    #[test]
    fn snapshot_bounds_validation_atomic_edit_and_no_echo() {
        let mut host = DepthStore::new();
        let selection = rect(3, 5, 9, 7);
        let mut guest = DepthStore::new();
        host.edit_mask(KEY, &selection, &Flat, |_, _, _| set(6, 1234))
            .unwrap();
        let snap = host.snapshot_patch(KEY);
        DepthStore::validate_patch(KEY, &snap, &FULL, &Flat).unwrap();
        guest.install_patch(KEY, &snap).unwrap();
        assert_eq!(guest.snapshot_patch(KEY), snap);
        assert!(guest.take_dirty().is_empty());
        assert_eq!(
            host.measure_mask(KEY, &FULL, &Flat),
            guest.measure_mask(KEY, &FULL, &Flat)
        );
        assert!(DepthStore::validate_patch(KEY, &snap, &rect(4, 5, 9, 7), &Flat).is_err());
        assert!(guest.cell_at(KEY, 64, 0).is_err());

        let mut impossible = vec![PATCH_FORMAT, 2];
        impossible.extend(1021u32.to_le_bytes());
        impossible.extend(0u64.to_le_bytes());
        assert!(DepthStore::validate_patch(KEY, &impossible, &FULL, &Flat).is_err());
        for malformed in [
            vec![],
            vec![2, 0],
            vec![PATCH_FORMAT, 5],
            vec![PATCH_FORMAT, 0, 1],
            vec![PATCH_FORMAT, 3, 0, 0, 0, 0],
            vec![PATCH_FORMAT, 3, 3, 3, 3, 3, 3, 3],
            vec![0; MAX_PATCH_BYTES + 1],
            vec![PATCH_FORMAT, 2, 0],
            snap[..snap.len() - 1].to_vec(),
        ] {
            assert!(guest.install_patch(KEY, &malformed).is_err());
            assert_eq!(guest.snapshot_patch(KEY), snap);
        }
        // Fehlendes Rollback würde die zuerst gültig bearbeitete Zelle stehenlassen.
        host.take_dirty();
        let err = host.edit_mask(KEY, &FULL, &Flat, |_, c, _| {
            if c == DepthCell::UNCHANGED {
                set(5, 21)
            } else {
                set(2000, 0)
            }
        });
        assert!(err.is_err());
        assert_eq!(host.snapshot_patch(KEY), snap);
        let checkpoint = host.checkpoint_patch(KEY);
        host.edit_mask(KEY, &selection, &Flat, |_, _, _| set(7, 45))
            .unwrap();
        host.restore_patch(checkpoint);
        assert_eq!(host.snapshot_patch(KEY), snap);
        assert!(host.take_dirty().is_empty());
        let absent = PatchKey {
            y: KEY.y + 1,
            ..KEY
        };
        let checkpoint = host.checkpoint_patch(absent);
        host.edit_mask(absent, &FULL, &Flat, |_, _, _| set(1, 2))
            .unwrap();
        host.restore_patch(checkpoint);
        assert_eq!(
            host.changed_keys_in_hex(KEY.hex).collect::<Vec<_>>(),
            vec![KEY]
        );
        assert!(host.take_dirty().is_empty());
        assert!(host.take_dirty().is_empty());
        guest.install_patch(KEY, &[PATCH_FORMAT, 0]).unwrap();
        assert_eq!(guest.stats().patches, 0);
        assert!(guest.take_dirty().is_empty());
    }

    #[test]
    fn canonical_dense_bound_and_host_guest_rejoin() {
        let mut host = DepthStore::new();
        // Schachbrett: jede Zelle erfordert einen unterschiedlichen Zustand
        // von allen direkten Nachbarn, somit maximaler Baum/Bytebedarf.
        let even: PatchBits = std::array::from_fn(|y| {
            if y % 2 == 0 {
                0x5555_5555_5555_5555
            } else {
                0xaaaa_aaaa_aaaa_aaaa
            }
        });
        let odd = even.map(|row| !row);
        host.edit_mask(KEY, &even, &Flat, |_, _, _| set(1, 10))
            .unwrap();
        host.edit_mask(KEY, &odd, &Flat, |_, _, _| set(2, 20))
            .unwrap();
        let snap = host.snapshot_patch(KEY);
        assert_eq!(snap.len(), MAX_PATCH_BYTES);
        assert_eq!(host.stats().tree_nodes, 5461);
        let mut rejoin = DepthStore::new();
        DepthStore::validate_patch(KEY, &snap, &FULL, &Flat).unwrap();
        rejoin.install_patch(KEY, &snap).unwrap();
        assert_eq!(rejoin.snapshot_patch(KEY), snap);
        let r = host
            .edit_mask(KEY, &even, &Flat, |_, _, _| set(2, 20))
            .unwrap();
        assert_eq!(r.removed_mm_cells()[0], 2048);
        let delta = host.snapshot_patch(KEY);
        assert_eq!(delta.len(), 14);
        rejoin.install_patch(KEY, &delta).unwrap();
        assert_eq!(
            host.measure_mask(KEY, &FULL, &Flat),
            rejoin.measure_mask(KEY, &FULL, &Flat)
        );
        // Kompaktes Snapshot-Schema, noch kein echter WebSocket.
    }

    #[test]
    fn malformed_columns() {
        assert!(
            Column::new(vec![Layer {
                material: 8,
                depth_mm: 1
            }])
            .is_err()
        );
        assert!(
            Column::new(vec![Layer {
                material: 0,
                depth_mm: 0
            }])
            .is_err()
        );
        assert!(
            Column::new(vec![Layer {
                material: 0,
                depth_mm: u32::MAX
            }])
            .is_err()
        );
        assert!(
            Column::new(vec![
                Layer {
                    material: 0,
                    depth_mm: 1
                };
                MAX_LAYERS + 1
            ])
            .is_err()
        );
        let mut store = DepthStore::new();
        assert!(
            store
                .edit_mask(KEY, &FULL, &Flat, |_, _, _| set(u32::MAX, 1))
                .is_err()
        );
        assert!(
            store
                .edit_mask(KEY, &FULL, &Flat, |_, _, _| set(1020, 1))
                .is_err()
        );
        assert_eq!(store.stats().patches, 0);
    }

    /// Opt-in, gleiche Hardware und Baseline für Wiederholbarkeit. E94 testet
    /// Speicher und Bytes, nicht E97-Balancing, Framerate oder Netzlatenz.
    #[test]
    #[ignore = "E90-Tiefenspeicher-Messung: --ignored --nocapture"]
    fn e90_workloads() {
        use crate::planet::grid::PlanetGrid;
        use std::time::Instant;

        let grid = PlanetGrid::new(2000.0, 10_000.0);
        assert_eq!(grid.len(), 4842);
        let nominal_cells = (grid.total_area_m2() * CELLS_PER_M2).round() as u64;
        let mut store = DepthStore::new();
        println!(
            "E94 grid={} area_m2={:.3} nominal_cells={} empty_payload={} dense_state_estimate_bytes={}",
            grid.len(),
            grid.total_area_m2(),
            nominal_cells,
            store.stats().owned_payload_bytes,
            u128::from(nominal_cells) * size_of::<DepthCell>() as u128
        );

        fn metrics(name: &str, store: &mut DepthStore, cells: u32, ms: f64) {
            let dirty = store.take_dirty();
            let wire: usize = dirty
                .iter()
                .map(|&key| store.snapshot_patch(key).len())
                .sum();
            let stats = store.stats();
            println!(
                "E94 {name} apply_ms={ms:.4} cells={cells} patches={} nodes={} payload_lower_bound_bytes={} dirty={} canonical_bytes={wire}",
                stats.patches,
                stats.tree_nodes,
                stats.owned_payload_bytes,
                dirty.len()
            );
        }

        // Tatsächlich 16 Referenzzellen (0,01 m²); Schmelze von einem mm
        // nach bewusst reiner Testwärmeaddition, kein Spielwert.
        let mask = rect(31, 31, 4, 4);
        let t = Instant::now();
        for _ in 0..1000 {
            store
                .edit_mask(KEY, &mask, &Flat, |_, old, _| {
                    set(old.removed_mm, old.residual_heat_uj + 19)
                })
                .unwrap();
        }
        metrics(
            "breath_1000",
            &mut store,
            16_000,
            t.elapsed().as_secs_f64() * 1000.0,
        );
        assert_eq!(store.cell_at(KEY, 31, 31).unwrap().residual_heat_uj, 19_000);

        // Realer 5×12m Rechteck-Fußabdruck über 32 Kacheln einer Feldmitte.
        // Clip in Zellkoordinaten, 96.000 Zellen, identisches starres Material.
        let mut track = Vec::new();
        let key = PatchKey {
            hex: HexId(0),
            x: 0,
            y: 0,
        };
        let (w, h) = (200i32, 480i32);
        for py in 0..(h + 63) / 64 {
            for px in 0..(w + 63) / 64 {
                track.push((
                    PatchKey {
                        x: px as i16,
                        y: py as i16,
                        ..key
                    },
                    rect(
                        0,
                        0,
                        (w - px * 64).min(64) as u8,
                        (h - py * 64).min(64) as u8,
                    ),
                ));
            }
        }
        let t = Instant::now();
        let mut total = 0;
        for (key, bits) in &track {
            let r = store
                .edit_mask(*key, bits, &Flat, |_, _, _| set(24, 73))
                .unwrap();
            total += r.changed_cells;
        }
        assert_eq!(total, 96_000);
        metrics(
            "wide_5x12m",
            &mut store,
            total,
            t.elapsed().as_secs_f64() * 1000.0,
        );
        let t = Instant::now();
        for (key, bits) in &track {
            store
                .edit_mask(*key, bits, &Flat, |_, _, _| DepthCell::FINISHED)
                .unwrap();
        }
        metrics(
            "wide_complete",
            &mut store,
            total,
            t.elapsed().as_secs_f64() * 1000.0,
        );

        // Weltweit verstreut: eine beliebige einzelne Restzelle im Zentrum
        // jedes vierten tatsächlichen Feldes, mit eigener Wärmemenge.
        let t = Instant::now();
        let sparse_key_count = grid.ids().step_by(4).count();
        for (i, hex) in grid.ids().step_by(4).enumerate() {
            let k = PatchKey { hex, x: 0, y: -1 };
            store
                .edit_mask(
                    k,
                    &rect((i % 64) as u8, ((i * 11) % 64) as u8, 1, 1),
                    &Mixed,
                    |_, _, _| set(2, i as u64 + 1),
                )
                .unwrap();
        }
        metrics(
            "sparse_world",
            &mut store,
            sparse_key_count as u32,
            t.elapsed().as_secs_f64() * 1000.0,
        );
        let bytes: Vec<_> = store
            .changed_keys()
            .map(|k| (k, store.snapshot_patch(k)))
            .collect();
        let mut restored = DepthStore::new();
        let t = Instant::now();
        for (key, bytes) in &bytes {
            restored.install_patch(*key, bytes).unwrap();
        }
        println!(
            "E94 snapshot patches={} bytes={} decode_ms={:.4} payload_lower_bound_bytes={}",
            bytes.len(),
            bytes.iter().map(|(_, b)| b.len()).sum::<usize>(),
            t.elapsed().as_secs_f64() * 1000.0,
            restored.stats().owned_payload_bytes
        );
        for (key, bytes) in &bytes {
            assert_eq!(restored.snapshot_patch(*key), *bytes);
        }
        assert_eq!(restored.stats().patches, store.stats().patches);
    }
}
