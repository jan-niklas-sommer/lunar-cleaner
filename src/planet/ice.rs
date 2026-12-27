//! Eine einzige Eisfläche für Spieler, Werkzeuge, Fahrzeuge und Roboter.
//! Erst berührte Felder erhalten Detaildaten. Abgeschlossene Felder benötigen keine Kacheln.

use super::{
    grid::PlanetGrid,
    patch::{self, *},
};
use crate::session::{SimSet, TickHits, TickThaw, types::*};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, btree_map::Entry};

type Coord = (i16, i16);
type MaskMap = BTreeMap<PatchKey, Box<PatchBits>>;

/// Nur unmittelbar neu freigelegte Zellen, ein repräsentativer Mittelpunkt pro Kachel.
/// Lokale Darstellungsdaten, ausdrücklich nicht Teil eines Spielstands/Snapshots.
#[derive(Clone, Copy, Debug)]
pub struct FreshThaw {
    pub hex: HexId,
    pub cause: Cause,
    pub dir: DVec3,
    pub area_m2: f64,
}
const MAX_FRESH_SAMPLES: usize = 160;

struct Field {
    rows: Rows,
    valid_count: u64,
    free_count: u64,
    // None in einem vorhandenen Eintrag: vollständig frei innerhalb des Felds.
    patches: BTreeMap<Coord, Option<Box<PatchBits>>>,
}
impl Field {
    fn new(grid: &PlanetGrid, hex: HexId) -> Self {
        let rows = Rows::of_hex(grid, hex);
        Self {
            valid_count: rows.cells(),
            rows,
            free_count: 0,
            patches: BTreeMap::new(),
        }
    }
}

#[derive(Resource)]
pub struct IceWorld {
    volume: Option<Box<super::volume_round::VolumeRound>>,
    partial: BTreeMap<HexId, Field>,
    done: BTreeSet<HexId>,
    areas: Vec<f64>,
    free_m2: Vec<f64>,
    total_area: f64,
    total_free: f64,
    finish_percent: f64,
    dirty_patches: BTreeSet<PatchKey>,
    dirty_hexes: BTreeSet<HexId>,
    redraw: bool,
    fresh: Vec<FreshThaw>,
}

#[derive(Default)]
pub struct DirtyIce {
    pub patches: Vec<PatchKey>,
    pub hexes: Vec<HexId>,
    pub all: bool,
}

#[derive(Serialize, Deserialize)]
struct StoredPatch {
    x: i16,
    y: i16,
    mixed: Option<Vec<u8>>,
}
#[derive(Serialize, Deserialize)]
struct StoredIce {
    version: u8,
    hex_count: u32,
    done: Vec<HexId>,
    open: Vec<(HexId, Vec<StoredPatch>)>,
}

impl IceWorld {
    pub fn new(grid: &PlanetGrid, finish_percent: f64) -> Self {
        Self {
            volume: None,
            areas: grid.ids().map(|h| grid.area_m2(h)).collect(),
            free_m2: vec![0.0; grid.len()],
            total_area: grid.total_area_m2(),
            total_free: 0.0,
            finish_percent,
            partial: BTreeMap::new(),
            done: BTreeSet::new(),
            dirty_patches: BTreeSet::new(),
            dirty_hexes: BTreeSet::new(),
            redraw: true,
            fresh: Vec::new(),
        }
    }

    pub fn volume(&self) -> Option<&super::volume_round::VolumeRound> { self.volume.as_deref() }
    pub fn volume_mut(&mut self) -> Option<&mut super::volume_round::VolumeRound> { self.volume.as_deref_mut() }
    pub fn install_volume(&mut self, volume: super::volume_round::VolumeRound) { self.volume = Some(Box::new(volume)); self.redraw = true; }

    /// Verarbeitet die echten Formen in der auf dem Netz übertragenen Reihenfolge.
    /// Erst nach allen Treffern des Ticks folgt der 98-%-Abschluss.
    fn footprints(
        &mut self,
        grid: &PlanetGrid,
        hits: &[SurfaceHit],
    ) -> BTreeMap<HexId, BTreeMap<Cause, u64>> {
        let mut tick = BTreeMap::new();
        for hit in hits {
            let limit = match hit.max_area_m2 {
                Some(a) if !a.is_finite() || a <= 0.0 => continue,
                Some(a) => (a * CELLS_PER_M2).floor() as u64,
                None => u64::MAX,
            };
            if limit == 0 {
                continue;
            }
            let r = grid.radius();
            let shape = match hit.shape {
                HitShape::Disc { center, radius_m } => patch::Outline::disc(center, radius_m, r),
                HitShape::Lane { from, to, width_m } => {
                    patch::Outline::band(from, to, width_m, width_m, r)
                }
                HitShape::Cone {
                    apex,
                    to,
                    end_width_m,
                } => patch::Outline::band(apex, to, 0.0, end_width_m, r),
            };
            let Some(shape) = shape else { continue };
            let mut candidates = MaskMap::new();
            for hex in shape.hexes(grid) {
                if self.done.contains(&hex) {
                    continue;
                }
                let field = self
                    .partial
                    .entry(hex)
                    .or_insert_with(|| Field::new(grid, hex));
                for piece in shape.raster(grid, hex, &field.rows) {
                    piece.for_each_patch(None, |x, y, mask| {
                        let old = match field.patches.get(&(x, y)) {
                            Some(None) => return,
                            Some(Some(bits)) => bits.as_ref(),
                            None => &EMPTY,
                        };
                        let new: PatchBits = std::array::from_fn(|i| mask[i] & !old[i]);
                        if new.iter().all(|&row| row == 0) {
                            return;
                        }
                        let target = candidates
                            .entry(PatchKey { hex, x, y })
                            .or_insert_with(|| Box::new(EMPTY));
                        for (a, b) in target.iter_mut().zip(new) {
                            *a |= b;
                        }
                    });
                }
            }
            limit_masks(&mut candidates, limit, grid, shape.origin);
            for (key, mut bits) in candidates {
                let added = count(&bits);
                if added == 0 {
                    continue;
                }
                // Vor dem OR mit alten Bits: ausschließlich wirklich neue Zellen.
                // Entfernte Maschinen brauchen nach vollem Budget keine weitere
                // Suche nach Zellmittelpunkten. Spieler dürfen sie verdrängen.
                let slot_for_fx = if hit.cause == Cause::Dev {
                    None
                } else if self.fresh.len() < MAX_FRESH_SAMPLES {
                    Some(self.fresh.len())
                } else if matches!(hit.cause, Cause::Player(_)) {
                    self.fresh
                        .iter()
                        .position(|old| !matches!(old.cause, Cause::Player(_)))
                } else {
                    None
                };
                if let Some(slot) = slot_for_fx
                    && let Some((x, y)) = nearest_bit(&bits, 0, 0, PATCH_CELLS as i32)
                {
                    let p = cell_center(
                        key.x as i32 * PATCH_CELLS as i32 + x,
                        key.y as i32 * PATCH_CELLS as i32 + y,
                    );
                    let sample = FreshThaw {
                        hex: key.hex,
                        cause: hit.cause,
                        dir: grid.from_local(key.hex, p),
                        area_m2: added as f64 / CELLS_PER_M2,
                    };
                    if slot == self.fresh.len() {
                        self.fresh.push(sample);
                    } else {
                        self.fresh[slot] = sample;
                    }
                }
                let f = self
                    .partial
                    .get_mut(&key.hex)
                    .expect("Feld der Trefferform");
                let slot = f.patches.entry((key.x, key.y)).or_insert(None);
                if let Some(old) = slot.as_ref() {
                    for (dst, src) in bits.iter_mut().zip(old.iter()) {
                        *dst |= *src;
                    }
                }
                *slot = if *bits == f.rows.mask(key.x, key.y) {
                    None
                } else {
                    Some(bits)
                };
                f.free_count += added;
                self.dirty_patches.insert(key);
                *tick
                    .entry(key.hex)
                    .or_insert_with(BTreeMap::new)
                    .entry(hit.cause)
                    .or_insert(0) += added;
            }
        }
        tick
    }

    fn set_area(&mut self, hex: HexId, value: f64) {
        let i = hex.0 as usize;
        self.total_free += value - self.free_m2[i];
        self.free_m2[i] = value;
        self.dirty_hexes.insert(hex);
    }

    fn complete(&mut self, hex: HexId) {
        self.partial.remove(&hex);
        self.done.insert(hex);
        self.set_area(hex, self.areas[hex.0 as usize]);
    }

    pub fn apply(&mut self, grid: &PlanetGrid, hits: &[SurfaceHit]) -> Vec<ThawDelta> {
        let mut output = Vec::new();
        for (hex, causes) in self.footprints(grid, hits) {
            let f = &self.partial[&hex];
            let area = self.areas[hex.0 as usize];
            let old = self.thawed_m2(hex);
            let direct_end = (f.free_count as f64 / CELLS_PER_M2).min(area);
            // Nicht die auf ganze Prozent gerundete Anzeige vergleichen. Bei 100 %
            // zählt alternativ die letzte gültige Rasterzelle (halbe Randzellen).
            let finished =
                direct_end * 100.0 >= area * self.finish_percent || f.free_count == f.valid_count;
            if finished {
                self.complete(hex)
            } else {
                self.set_area(hex, direct_end)
            }
            let mut available = (direct_end - old).max(0.0);
            let n = causes.len();
            for (idx, (cause, cells)) in causes.into_iter().enumerate() {
                let direct_m2 = (cells as f64 / CELLS_PER_M2).min(available);
                available -= direct_m2;
                let completed = finished && idx + 1 == n;
                output.push(ThawDelta {
                    hex,
                    cause,
                    direct_m2,
                    auto_m2: if completed {
                        (area - direct_end).max(0.0)
                    } else {
                        0.0
                    },
                    completed,
                    hex_thawed_m2: self.thawed_m2(hex),
                });
            }
        }
        output
    }

    pub fn replay(&mut self, grid: &PlanetGrid, hits: &[SurfaceHit], thaw: &[ThawDelta]) {
        self.footprints(grid, hits);
        for d in thaw {
            if d.hex.0 as usize >= self.areas.len() || !d.hex_thawed_m2.is_finite() {
                continue;
            }
            if d.completed {
                self.complete(d.hex);
            } else if !self.done.contains(&d.hex) {
                self.set_area(
                    d.hex,
                    d.hex_thawed_m2.clamp(0.0, self.areas[d.hex.0 as usize]),
                );
            }
        }
    }

    pub fn progress(&self, hex: HexId) -> f64 {
        if let Some(volume) = self.volume() { return volume.excavation.progress(hex); }
        self.areas
            .get(hex.0 as usize)
            .map_or(0.0, |a| (self.thawed_m2(hex) / a).clamp(0.0, 1.0))
    }
    pub fn thawed_m2(&self, hex: HexId) -> f64 {
        if let Some(volume) = self.volume() { return if volume.excavation.is_complete(hex) { self.areas.get(hex.0 as usize).copied().unwrap_or(0.0) } else { 0.0 }; }
        self.free_m2.get(hex.0 as usize).copied().unwrap_or(0.0)
    }
    pub fn is_complete(&self, hex: HexId) -> bool {
        if let Some(volume) = self.volume() { return volume.excavation.is_complete(hex); }
        self.done.contains(&hex)
    }
    pub fn completed_count(&self) -> u32 {
        if let Some(volume) = self.volume() { return volume.excavation.completed_count() as u32; }
        self.done.len() as u32
    }
    pub fn all_complete(&self) -> bool {
        if let Some(volume) = self.volume() { return !self.areas.is_empty() && volume.excavation.completed_count()==self.areas.len(); }
        !self.areas.is_empty() && self.done.len() == self.areas.len()
    }
    pub fn total_thawed_m2(&self) -> f64 {
        if let Some(volume) = self.volume() { return volume.excavation.field_ledgers().filter(|(_,f)|f.completed).map(|(h,_)|self.areas[h.0 as usize]).sum(); }
        if self.all_complete() {
            self.total_area
        } else {
            self.total_free.clamp(0.0, self.total_area)
        }
    }
    pub fn total_progress(&self) -> f64 {
        if let Some(volume) = self.volume() { return volume.field_progress_mean(self.areas.len()); }
        self.total_thawed_m2() / self.total_area
    }

    pub fn is_ice(&self, grid: &PlanetGrid, dir: DVec3) -> bool {
        if let Some(volume) = self.volume() { return volume.sample(grid,dir).map_or(true,|s|s.remaining_m>0.0); }
        if !dir.is_finite() || dir.length_squared() <= 0.0 {
            return true;
        }
        let hex = grid.hex_at(dir);
        if self.done.contains(&hex) {
            return false;
        }
        let p = grid.to_local(hex, dir) / CELL_M;
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        match self.patch(PatchKey {
            hex,
            x: (x >> 6) as i16,
            y: (y >> 6) as i16,
        }) {
            PatchView::Ice => true,
            PatchView::Free => false,
            PatchView::Mixed(bits) => bits[(y & 63) as usize] & (1u64 << (x & 63)) == 0,
        }
    }
    pub fn patch(&self, key: PatchKey) -> PatchView<'_> {
        if self.done.contains(&key.hex) {
            return PatchView::Free;
        }
        match self
            .partial
            .get(&key.hex)
            .and_then(|f| f.patches.get(&(key.x, key.y)))
        {
            Some(None) => PatchView::Free,
            Some(Some(bits)) => PatchView::Mixed(bits),
            None => PatchView::Ice,
        }
    }
    pub fn touched_patches(&self, hex: HexId) -> Vec<PatchKey> {
        self.partial.get(&hex).map_or_else(Vec::new, |f| {
            f.patches
                .keys()
                .map(|&(x, y)| PatchKey { hex, x, y })
                .collect()
        })
    }

    /// Ein garantiert noch vereister Zellmittelpunkt je Suchkachel.
    pub fn remaining_ice(&self, grid: &PlanetGrid, hex: HexId, spacing_m: f64) -> Vec<DVec3> {
        if hex.0 as usize >= self.areas.len()
            || self.is_complete(hex)
            || !spacing_m.is_finite()
            || spacing_m <= 0.0
        {
            return Vec::new();
        }
        let tmp;
        let rows = if let Some(f) = self.partial.get(&hex) {
            &f.rows
        } else {
            tmp = Rows::of_hex(grid, hex);
            &tmp
        };
        let cells = (spacing_m / CELL_M).ceil().clamp(1.0, 1_000_000.0) as u32;
        // Für große Abstände mehrere 64er-Kacheln bündeln, für kleine unterteilen.
        let stride = if cells >= 64 {
            cells.div_ceil(64) * 64
        } else {
            cells.next_power_of_two()
        } as i32;
        let step = stride.min(64);
        let mut selected: BTreeMap<(i32, i32), (f64, DVec2)> = BTreeMap::new();
        rows.for_each_patch(None, |px, py, valid| {
            let key=PatchKey{hex,x:px,y:py};
            let available=if let Some(volume)=self.volume(){
                // A partially thinned column is still work. E94 finished
                // regions subtract sparse bit ranges, retaining the exact
                // representative-cell search even for scattered tiny remains.
                let mut available=*valid;
                volume.excavation.depth().visit_changed_regions(key,|region,cell|{
                    if cell==super::depth_store::DepthCell::FINISHED {
                        let bits=span_mask(i32::from(region.x),i32::from(region.x)+i32::from(region.size));
                        for row in usize::from(region.y)..usize::from(region.y)+usize::from(region.size){available[row]&=!bits;}
                    }
                });
                available
            }else{match self.patch(key){
                PatchView::Free=>return,PatchView::Ice=>*valid,
                PatchView::Mixed(bits)=>std::array::from_fn(|i|valid[i]&!bits[i]),
            }};
            for y in (0..64).step_by(step as usize) {
                for x in (0..64).step_by(step as usize) {
                    let Some((cx, cy)) = nearest_bit(&available, x, y, step) else {
                        continue;
                    };
                    let ax = px as i32 * 64 + cx;
                    let ay = py as i32 * 64 + cy;
                    let bucket = (ax.div_euclid(stride), ay.div_euclid(stride));
                    let p = cell_center(ax, ay);
                    let center = DVec2::new(bucket.0 as f64 + 0.5, bucket.1 as f64 + 0.5)
                        * (stride as f64 * CELL_M);
                    let dist = p.distance_squared(center);
                    match selected.entry(bucket) {
                        Entry::Vacant(e) => {
                            e.insert((dist, p));
                        }
                        Entry::Occupied(mut e) if dist < e.get().0 => {
                            e.insert((dist, p));
                        }
                        _ => (),
                    }
                }
            }
        });
        selected
            .into_values()
            .map(|(_, p)| grid.from_local(hex, p))
            .collect()
    }
    /// Abholen genau einmal nach dem bestätigten Tick, auch beim Gast-Replay.
    pub fn take_fresh_thaw(&mut self) -> Vec<FreshThaw> {
        std::mem::take(&mut self.fresh)
    }

    pub fn take_dirty(&mut self) -> DirtyIce {
        DirtyIce {
            patches: std::mem::take(&mut self.dirty_patches)
                .into_iter()
                .collect(),
            hexes: std::mem::take(&mut self.dirty_hexes).into_iter().collect(),
            all: std::mem::take(&mut self.redraw),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let open = self
            .partial
            .iter()
            .filter(|(_, field)| field.free_count != 0)
            .map(|(&h, f)| {
                let list = f
                    .patches
                    .iter()
                    .map(|(&(x, y), b)| StoredPatch {
                        x,
                        y,
                        mixed: b.as_ref().map(|bits| pack(bits)),
                    })
                    .collect();
                (h, list)
            })
            .collect();
        postcard::to_stdvec(&StoredIce {
            version: 1,
            hex_count: self.areas.len() as u32,
            done: self.done.iter().copied().collect(),
            open,
        })
        .expect("Eisdaten serialisierbar")
    }

    pub fn decode(&mut self, grid: &PlanetGrid, data: &[u8]) -> Result<(), String> {
        let (saved, tail): (StoredIce, _) =
            postcard::take_from_bytes(data).map_err(|e| e.to_string())?;
        if !tail.is_empty() || saved.version != 1 || saved.hex_count as usize != grid.len() {
            return Err("Eisstand passt nicht zum Raster".into());
        }
        let mut next = Self::new(grid, self.finish_percent);
        for h in saved.done {
            if h.0 as usize >= grid.len() || next.is_complete(h) {
                return Err("Ungültiges fertiges Feld".into());
            }
            next.complete(h);
        }
        for (h, patches) in saved.open {
            if h.0 as usize >= grid.len()
                || next.is_complete(h)
                || next.partial.contains_key(&h)
                || patches.is_empty()
            {
                return Err("Ungültiges offenes Feld".into());
            }
            let mut field = Field::new(grid, h);
            for StoredPatch { x, y, mixed } in patches {
                let valid = field.rows.mask(x, y);
                let current = match mixed {
                    None => valid,
                    Some(data) => unpack(&data).ok_or("Ungültige Eis-Bitmaske")?,
                };
                let n = count(&current);
                if n == 0
                    || current.iter().zip(valid).any(|(b, v)| b & !v != 0)
                    || field
                        .patches
                        .insert((x, y), (current != valid).then(|| Box::new(current)))
                        .is_some()
                {
                    return Err("Ungültige oder doppelte Eiskachel".into());
                }
                field.free_count += n;
            }
            next.set_area(
                h,
                (field.free_count as f64 / CELLS_PER_M2).min(grid.area_m2(h)),
            );
            next.partial.insert(h, field);
        }
        *self = next;
        Ok(())
    }
}

/// Bei Leistungsbegrenzung zählen zuerst Zellen nahe beim Trefferursprung.
/// Falls fast die ganze Form bezahlt ist, werden stattdessen die wenigen fernsten gestrichen.
pub(super) fn limit_masks(masks: &mut MaskMap, limit: u64, grid: &PlanetGrid, origin: DVec3) {
    let count_all: u64 = masks.values().map(|b| count(b)).sum();
    if limit >= count_all {
        return;
    }
    let keep = limit <= count_all - limit;
    let n = if keep { limit } else { count_all - limit } as usize;
    if n == 0 {
        masks.clear();
        return;
    }
    let order = |d: f64| if keep { d.to_bits() } else { !d.to_bits() };
    let mut sorted = Vec::with_capacity(masks.len());
    for &key in masks.keys() {
        let o = grid.to_local(key.hex, origin);
        let lo = cell_center(key.x as i32 * 64, key.y as i32 * 64);
        let hi = lo + DVec2::splat(63.0 * CELL_M);
        let bound = if keep {
            o.distance_squared(o.clamp(lo, hi))
        } else {
            (lo - o).abs().max((hi - o).abs()).length_squared()
        };
        sorted.push((order(bound), key, o));
    }
    sorted.sort_unstable_by_key(|(score, k, _)| (*score, *k));
    let mut best: BinaryHeap<(u64, PatchKey, usize, u32)> = BinaryHeap::new();
    for (bound, key, o) in sorted {
        if best.len() == n && best.peek().is_some_and(|x| bound > x.0) {
            break;
        }
        for (row, &value) in masks[&key].iter().enumerate() {
            let mut set = value;
            while set != 0 {
                let col = set.trailing_zeros();
                set &= set - 1;
                let p = cell_center(
                    key.x as i32 * 64 + col as i32,
                    key.y as i32 * 64 + row as i32,
                );
                let entry = (order(o.distance_squared(p)), key, row, col);
                if best.len() < n {
                    best.push(entry);
                } else if best.peek().is_some_and(|highest| entry < *highest) {
                    *best.peek_mut().unwrap() = entry;
                }
            }
        }
    }
    if keep {
        masks.clear();
    }
    for (_, key, y, x) in best {
        if keep {
            masks.entry(key).or_insert_with(|| Box::new(EMPTY))[y] |= 1u64 << x;
        } else {
            masks.get_mut(&key).unwrap()[y] &= !(1u64 << x);
        }
    }
}

pub struct IcePlugin;
impl Plugin for IcePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, thaw_tick.in_set(SimSet::Thaw));
    }
}
fn thaw_tick(
    grid: Res<PlanetGrid>,
    mut ice: ResMut<IceWorld>,
    hits: Res<TickHits>,
    mut thaw: ResMut<TickThaw>,
    mut volume_tick: Option<ResMut<crate::session::TickVolume>>,
    mut ledger: Option<ResMut<crate::economy::ledger::Ledger>>,
    balancing: Option<Res<crate::balancing::Balancing>>,
    frozen:Option<Res<crate::session::FrozenCampaignProfile>>,
    research:Option<Res<crate::economy::research::ResearchState>>,
    role:Option<Res<crate::session::Role>>,
    epoch:Option<Res<crate::session::SnapshotEpoch>>,
    mut natural:Option<ResMut<super::reaction_runtime::ReactionRuntime>>,
) {
    if let Some(volume) = ice.volume_mut() {
        let (Some(ledger), Some(values), Some(tick)) = (ledger.as_deref_mut(),balancing.as_deref(),volume_tick.as_deref_mut()) else {
            error!("Volumenrunde ohne Ledger/Hostprofil"); return;
        };
        if hits.0.iter().any(|h|h.thermal.is_none() && !matches!(h.cause,Cause::Dev)) { error!("Volumenmodus: Treffer ohne autoritatives Wärmeprofil verworfen"); }
        let offers:Vec<_> = hits.0.iter().filter(|s|!matches!(s.cause,Cause::Natural(_))).filter_map(|s|s.thermal.map(|thermal|super::excavation::VolumeHit{surface:*s,thermal})).collect();
        let mut natural_stamp=None;
        let result=match (natural.as_deref_mut(),role.as_deref(),epoch.as_deref(),frozen.as_deref(),research.as_deref()){
            (Some(source),Some(role),Some(epoch),Some(frozen),Some(research)) if source.active(epoch.0)=>{
                // Exactly one prepared host pulse plan and exactly one real
                // E97/E101 transaction; no raw client Natural cause accepted.
                match source.prepare_tick(*role,epoch.0,volume,&grid){
                    Ok(_)=>{natural_stamp=Some((*role,epoch.0));volume.process_with_environment(&grid,values,ledger,&offers,frozen.settings(),research,source,*role,epoch.0)}
                    Err(e)=>{error!("E202 source stage: {e}");volume.process_with_research(&grid,values,ledger,&offers,Some(frozen.settings()),Some(research))}
                }
            }
            _=>volume.process_with_research(&grid,values,ledger,&offers,frozen.as_deref().map(|p|p.settings()),research.as_deref()),
        };
        match result {
            Ok((report,receipt))=>{
                if let (Some(source),Some((role,epoch)))=(natural.as_deref_mut(),natural_stamp){
                    if let Err(e)=source.finish_confirmed(role,epoch,volume,&grid,&report,receipt.as_ref()){
                        // The actual depth/account transaction is already
                        // confirmed. Never repeat it or claim source success.
                        error!("E202 confirmed source state fault: {e}");
                    }
                }
                // Only real fully completed fields carry legacy completion information;
                // partial volume never masquerades as paid square metres.
                thaw.0=report.deltas.iter().filter(|d|d.completed).map(|d|ThawDelta{hex:d.hex,cause:d.cause,direct_m2:0.0,auto_m2:0.0,completed:true,hex_thawed_m2:grid.area_m2(d.hex)}).collect();
                tick.deltas=report.deltas;
                tick.contacts=report.contacts;
                tick.receipt=receipt;
            }
            Err(e)=>{
                if let (Some(source),Some((role,epoch)))=(natural.as_deref_mut(),natural_stamp){
                    if let Err(reason)=source.finish_rejected(role,epoch,volume,&grid){error!("E202 rejected source state: {reason}");}
                }
                error!("Volumenabtrag atomar verworfen: {e}");
            }
        }
        return;
    }
    if !hits.0.is_empty() {
        thaw.0 = ice.apply(&grid, &hits.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hit(dir: DVec3, radius_m: f64, player: PlayerId) -> SurfaceHit {
        SurfaceHit {
            cause: Cause::Player(player),
            shape: HitShape::Disc {
                center: dir,
                radius_m,
            },
            thermal: None,
            max_area_m2: None,
        }
    }

    #[test]
    fn doppelte_treffer_bezahlen_nur_einmal_und_snapshot_ist_verlustfrei() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let mut host = IceWorld::new(&grid, 98.0);
        let dir = grid.center(HexId(0));
        let hits = [
            hit(dir, 0.06, PlayerId::HOST),
            hit(dir, 0.06, PlayerId::GUEST),
        ];
        let deltas = host.apply(&grid, &hits);
        assert_eq!(deltas.len(), 1);
        assert_eq!(deltas[0].cause, Cause::Player(PlayerId::HOST));
        assert!(deltas[0].direct_m2 > 0.0 && !host.is_ice(&grid, dir));
        assert!(host.apply(&grid, &hits).is_empty());
        let mut guest = IceWorld::new(&grid, 98.0);
        guest.replay(&grid, &hits, &deltas);
        assert_eq!(guest.encode(), host.encode());
        assert_eq!(guest.total_thawed_m2(), host.total_thawed_m2());
        let saved = host.encode();
        let mut joined = IceWorld::new(&grid, 98.0);
        joined.decode(&grid, &saved).unwrap();
        assert_eq!(joined.encode(), saved);
        assert!(!joined.is_ice(&grid, dir));
        assert!(joined.take_dirty().all);
    }

    #[test]
    fn spur_an_grenze_trifft_beide_felder() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let h = HexId(0);
        let n = grid.neighbors(h)[0];
        let mut ice = IceWorld::new(&grid, 98.0);
        let mid = (grid.center(h) + grid.center(n)).normalize();
        let from = mid.lerp(grid.center(h), 0.2).normalize();
        let to = mid.lerp(grid.center(n), 0.2).normalize();
        let lane = SurfaceHit {
            cause: Cause::Dev,
            shape: HitShape::Lane {
                from,
                to,
                width_m: 0.18,
            },
            thermal: None,
            max_area_m2: None,
        };
        let deltas = ice.apply(&grid, &[lane]);
        assert_eq!(deltas.len(), 2);
        for id in [h, n] {
            assert!(ice.progress(id) > 0.0);
            assert!(!ice.is_complete(id));
        }
        assert!(ice.apply(&grid, &[lane]).is_empty());
    }

    #[test]
    fn feldabschluss_nur_bei_wirklichem_schwellwert_einmal() {
        let grid = PlanetGrid::new(3.0, 12.0);
        let h = HexId(0);
        let n = grid.neighbors(h)[0];
        let center = grid.center(h);
        let mut ice = IceWorld::new(&grid, 98.0);
        // Mit unverändertem Randraster: vorher wenige Zellen unter der absoluten 98-%-Schwelle.
        let prior = (grid.area_m2(h) * 0.98 * CELLS_PER_M2).floor() as u64 - 2;
        for id in [h, n] {
            let mut field = Field::new(&grid, id);
            field.free_count = prior;
            ice.partial.insert(id, field);
            ice.set_area(id, prior as f64 / CELLS_PER_M2);
        }
        let d = ice.apply(&grid, &[hit(center, 0.07, PlayerId::HOST)]);
        assert_eq!(d.len(), 1);
        assert!(d[0].completed && d[0].auto_m2 > 0.0);
        assert!(ice.is_complete(h));
        assert!(!ice.is_complete(n));
        assert_eq!(ice.completed_count(), 1);
        assert!(ice.touched_patches(h).is_empty());
        assert!(
            ice.apply(&grid, &[hit(center, 0.07, PlayerId::HOST)])
                .is_empty()
        );
    }

    #[test]
    fn begrenzte_leistung_schmilzt_vom_ursprung_her() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let h = HexId(0);
        let mut ice = IceWorld::new(&grid, 98.0);
        let mut pulse = hit(grid.center(h), 0.3, PlayerId::HOST);
        pulse.max_area_m2 = Some(0.01);
        let d = ice.apply(&grid, &[pulse]);
        assert_eq!(d.len(), 1);
        assert!((d[0].direct_m2 - 0.01).abs() < 1e-12);
        assert!(!ice.is_ice(&grid, grid.center(h)));
        assert!(ice.is_ice(&grid, grid.from_local(h, DVec2::new(0.24, 0.0))));
    }
}
