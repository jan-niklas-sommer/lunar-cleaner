//! E227 R9 experimental conservative edited-ice shoulder. This pure lower
//! envelope gives actual changed cells a local, continuously rising influence
//! on nearby real retained columns. It never writes authoritative depth, mass,
//! material, rewards, or collision independently of SurfaceQuery.
//! Cache/integration deliberately separate; opt in only after same-scene QA.
use std::sync::OnceLock;

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("EISPLANET_E227_EDIT_SHOULDER").is_ok_and(|v| v == "1"))
}
/// Technical local derived-geometry limit (not a class step/fuel/tuning value).
/// Preserve at least 65% of R8's actual positive geometric depth, and remove
/// at most one metre of its top shape. Very tall actual ice walls remain real.
const MAX_DROP_M: f64 = 1.;
const MIN_RETAINED_RATIO: f64 = 0.65;

/// Shared immutable lower envelope of translated parabolas on one discrete
/// reference axis. Each finite value is an actual sampled edited column; an
/// absent candidate is +infinity. Convex parabola intersections yield exact
/// O(n) lower-envelope construction, not a heuristic nearest-point shortcut.
fn lower_envelope_1d(
    input: &[f64],
    out: &mut [f64],
    a: f64,
    idx: &mut Vec<usize>,
    cut: &mut Vec<f64>,
) {
    debug_assert_eq!(input.len(), out.len());
    debug_assert!(a.is_finite() && a > 0.);
    idx.clear();
    cut.clear();
    for (q, &f) in input.iter().enumerate() {
        if !f.is_finite() {
            continue;
        }
        let mut start = f64::NEG_INFINITY;
        while let Some(&v) = idx.last() {
            // f(q)+a*xq² - f(v)-a*xv² = 2a(q-v)x at equality.
            let qf = q as f64;
            let vf = v as f64;
            start = ((f + a * qf * qf) - (input[v] + a * vf * vf)) / (2. * a * (qf - vf));
            if start > *cut.last().unwrap() {
                break;
            }
            idx.pop();
            cut.pop();
        }
        if idx.is_empty() {
            start = f64::NEG_INFINITY;
        }
        idx.push(q);
        cut.push(start);
    }
    if idx.is_empty() {
        out.fill(f64::INFINITY);
        return;
    }
    let mut k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        let q = q as f64;
        while k + 1 < idx.len() && cut[k + 1] < q {
            k += 1;
        }
        let d = q - idx[k] as f64;
        *o = input[idx[k]] + a * d * d;
    }
}
/// Exact separable two-dimensional minimum `min_j(depth_j + a*distance²)`.
/// Separate passes share same arithmetic on all patches. Input dimensions
/// are the true reference-cell lattice plus fixed overlap halo, not LODs.
pub(crate) fn squared_lower_envelope(
    input: &[f64],
    width: usize,
    height: usize,
    a: f64,
) -> Option<Vec<f64>> {
    if width == 0
        || height == 0
        || width.checked_mul(height)? != input.len()
        || !a.is_finite()
        || a <= 0.
        || input.iter().any(|&v| v.is_nan() || v < 0.)
    {
        return None;
    }
    let mut result = vec![f64::INFINITY; input.len()];
    let mut temp = vec![f64::INFINITY; input.len()];
    let mut idx = Vec::with_capacity(width.max(height));
    let mut cut = Vec::with_capacity(idx.capacity());
    for y in 0..height {
        lower_envelope_1d(
            &input[y * width..(y + 1) * width],
            &mut temp[y * width..(y + 1) * width],
            a,
            &mut idx,
            &mut cut,
        );
    }
    let mut line = vec![0.; height];
    let mut out = vec![0.; height];
    for x in 0..width {
        for y in 0..height {
            line[y] = temp[y * width + x];
        }
        lower_envelope_1d(&line, &mut out, a, &mut idx, &mut cut);
        for y in 0..height {
            result[y * width + x] = out[y];
        }
    }
    Some(result)
}
/// The common maximum initial ice depth of the immutable profile gives a
/// finite physical influence radius: a candidate at/after halo costs >= every
/// possible retained height and cannot lower the result. Deterministic across
/// adjacent cache patches, independent of their local height statistics.
pub(crate) fn coefficient(max_initial_depth_m: f64, halo_cells: usize) -> Option<f64> {
    if !max_initial_depth_m.is_finite() || max_initial_depth_m <= 0. || halo_cells == 0 {
        return None;
    }
    Some(max_initial_depth_m / (halo_cells as f64).powi(2))
}
/// R8 actual shape is already conservative. This R9 candidate may only lower
/// its real derived top, leave clear bed exactly clear and positive remnants
/// visible/physically present. No low-neighbor candidate means exact R8.
/// Smooth fade protects a rotated chart junction until a canonical shared
/// wider strip is available; old shared exact edge remains unchanged.
pub(crate) fn apply_center_delta(base: f64, delta: f64) -> f64 {
    (base - delta)
        .max(base - MAX_DROP_M)
        .max(base * MIN_RETAINED_RATIO)
        .min(base)
}
pub(crate) fn retained_shape(base: f64, lower: f64, fade: f64) -> Option<f64> {
    if !base.is_finite() || base < 0. || lower.is_nan() || lower < 0. || !fade.is_finite() {
        return None;
    }
    if base == 0. || lower >= base || fade <= 0. {
        return Some(base);
    }
    let floor = (base - MAX_DROP_M).max(base * MIN_RETAINED_RATIO);
    let next = lower.max(floor).min(base);
    Some(base - (base - next) * fade.clamp(0., 1.))
}

use super::{
    depth_store::GeometryPatchStamp,
    excavation::ExcavationWorld,
    grid::PlanetGrid,
    patch::{CELL_M, PATCH_CELLS, PatchKey, cell_center},
    relief::ReliefWorld,
    strata::StrataWorld,
};
use crate::session::types::HexId;
use bevy::math::DVec3;
use std::collections::BTreeMap;

pub(crate) const HALO_CELLS: usize = PATCH_CELLS / 2;
const SIDE: usize = PATCH_CELLS + 2 * HALO_CELLS;
const CACHE_ENTRIES: usize = 96; // at most 3.0 MiB of f64 real center deltas
const HALO_M: f64 = CELL_M * HALO_CELLS as f64;
/// Local-chart support extent must include the broader shoulder plus the
/// shared fan's next true reference cell when certifying an untouched disk.
pub(crate) const SUPPORT_DEPENDENCY_M: f64 = HALO_M + CELL_M;

#[derive(Default)]
pub(crate) struct EditShoulderCache {
    entries: BTreeMap<PatchKey, CacheEntry>,
    access: u64,
    builds: u64,
    hits: u64,
    validated: u64,
}
struct CacheEntry {
    checked: Option<(u64, u64)>,
    stamp: Vec<(PatchKey, GeometryPatchStamp)>,
    // Exact change relative to R8 at each actual saved cell centre. A None
    // stores a proved no-impact patch (e.g. residual heat only).
    delta: Option<Box<[f64]>>,
    last_used: u64,
}
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CacheStats {
    pub entries: usize,
    pub bytes: usize,
    pub builds: u64,
    pub hits: u64,
    pub validated: u64,
}
impl EditShoulderCache {
    #[cfg(test)]
    pub(crate) fn stats(&self) -> CacheStats {
        CacheStats {
            entries: self.entries.len(),
            bytes: self
                .entries
                .values()
                .filter_map(|x| x.delta.as_ref())
                .map(|x| x.len() * std::mem::size_of::<f64>())
                .sum(),
            builds: self.builds,
            hits: self.hits,
            validated: self.validated,
        }
    }
    fn stamp_matches(entry: &mut CacheEntry, exc: &ExcavationWorld) -> bool {
        let d = exc.depth();
        let generation = d.geometry_generation();
        if generation.is_some() && generation == entry.checked {
            return true;
        }
        // Never reuse a candidate across replacement depth stores/snapshots,
        // even if an old uniform stamp happens to have the same raw value.
        if !matches!((entry.checked,generation),(Some((a,_)),Some((b,_))) if a==b) {
            return false;
        }
        if !entry
            .stamp
            .iter()
            .all(|(k, s)| d.matches_geometry_stamp(*k, s))
        {
            return false;
        }
        entry.checked = generation;
        true
    }
    fn get(
        &mut self,
        grid: &PlanetGrid,
        relief: &ReliefWorld,
        strata: &StrataWorld,
        exc: &ExcavationWorld,
        key: PatchKey,
        x: u8,
        y: u8,
    ) -> Option<f64> {
        if self.access == u64::MAX {
            self.entries.clear();
            self.access = 0;
        }
        self.access += 1;
        let at = self.access;
        let mut valid = false;
        if let Some(entry) = self.entries.get_mut(&key) {
            let old = entry.checked;
            if Self::stamp_matches(entry, exc) {
                valid = true;
                entry.last_used = at;
                if old != entry.checked {
                    self.validated = self.validated.saturating_add(1);
                }
            }
        }
        let pos = usize::from(y) * PATCH_CELLS + usize::from(x);
        if valid {
            self.hits = self.hits.saturating_add(1);
            return self
                .entries
                .get(&key)?
                .delta
                .as_ref()
                .and_then(|d| d.get(pos).copied())
                .filter(|d| *d > 1e-10);
        }
        self.entries.remove(&key);
        let neighbor_keys = dependency_patches(key);
        if !neighbor_keys
            .iter()
            .any(|&p| exc.depth().patch_has_changes(p))
        {
            return None;
        }
        let stamp = neighbor_keys
            .iter()
            .map(|&p| (p, exc.depth().geometry_stamp(p)))
            .collect();
        let delta = build_patch(grid, relief, strata, exc, key)?;
        self.builds = self.builds.saturating_add(1);
        if self.entries.len() >= CACHE_ENTRIES {
            // Fixed capacity, deterministic LRU; Weak stamps do not retain
            // past COW payloads and this cache creates no far world geometry.
            if let Some(old) = self
                .entries
                .iter()
                .min_by_key(|(k, v)| (v.last_used, **k))
                .map(|(k, _)| *k)
            {
                self.entries.remove(&old);
            }
        }
        let result = delta
            .as_ref()
            .and_then(|d| d.get(pos).copied())
            .filter(|d| *d > 1e-10);
        self.entries.insert(
            key,
            CacheEntry {
                checked: exc.depth().geometry_generation(),
                stamp,
                delta,
                last_used: at,
            },
        );
        result
    }
}
/// Half-patch influence plus one fan-neighbor cell is strictly within the
/// same 3x3 patch-owner set as the existing dirty normal halo. At chart
/// seams R9 fades to R8, so no foreign projection cache owner can disagree.
pub(crate) fn dependency_patches(key: PatchKey) -> Vec<PatchKey> {
    let mut keys = Vec::with_capacity(9);
    for dy in -1i16..=1 {
        for dx in -1i16..=1 {
            if let (Some(x), Some(y)) = (key.x.checked_add(dx), key.y.checked_add(dy)) {
                keys.push(PatchKey { hex: key.hex, x, y });
            }
        }
    }
    keys
}
fn local_key(hex: HexId, x: i32, y: i32) -> Option<(PatchKey, u8, u8)> {
    let n = PATCH_CELLS as i32;
    Some((
        PatchKey {
            hex,
            x: i16::try_from(x.div_euclid(n)).ok()?,
            y: i16::try_from(y.div_euclid(n)).ok()?,
        },
        x.rem_euclid(n) as u8,
        y.rem_euclid(n) as u8,
    ))
}
fn edge_planes(grid: &PlanetGrid, hex: HexId) -> Vec<DVec3> {
    let c = grid.center(hex);
    grid.neighbors(hex)
        .iter()
        .map(|&n| (c - grid.center(n)).normalize())
        .collect()
}
fn fade_for(grid: &PlanetGrid, planes: &[DVec3], dir: DVec3) -> f64 {
    let border = planes
        .iter()
        .map(|p| dir.dot(*p) * grid.radius())
        .fold(f64::INFINITY, f64::min);
    let t = ((border - HALO_M - 2. * CELL_M) / HALO_M).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Cheap precondition for entering the broader shared shape path. Nothing in
/// the far/untouched world or canonical chart boundary gets a new geometric
/// owner. This test remains true for a real nearby *future* edit dependency.
pub(crate) fn relevant(grid: &PlanetGrid, exc: &ExcavationWorld, dir: DVec3) -> bool {
    let Some(dir) = dir.try_normalize() else {
        return false;
    };
    let hex = grid.hex_at(dir);
    if exc.is_complete(hex) || exc.depth().changed_keys_in_hex(hex).next().is_none() {
        return false;
    }
    let p = (grid.to_local(hex, dir) / CELL_M).floor();
    if !p.is_finite() || p.abs().max_element() > f64::from(i32::MAX - 2) {
        return false;
    }
    let Some((key, _, _)) = local_key(hex, p.x as i32, p.y as i32) else {
        return false;
    };
    // Require canonical exact R8 in this ghost-free chart boundary band.
    let c = grid.center(hex);
    if grid.neighbors(hex).iter().any(|&neighbor| {
        dir.dot((c - grid.center(neighbor)).normalize()) * grid.radius() <= HALO_M + 2. * CELL_M
    }) {
        return false;
    }
    exc.depth().patch_has_changes(key)
        || (-1i16..=1).any(|dy| {
            (-1i16..=1).any(|dx| match (key.x.checked_add(dx), key.y.checked_add(dy)) {
                (Some(x), Some(y)) => exc.depth().patch_has_changes(PatchKey { hex, x, y }),
                _ => false,
            })
        })
}
/// Actual R9 geometric delta of this real owning E97 reference cell. Called
/// only after relevant() / explicit near-preview source; no local cache on
/// the ordinary raw/R8 modes. A lock failure conservatively uses old shape.
pub(crate) fn center_delta(
    grid: &PlanetGrid,
    relief: &ReliefWorld,
    strata: &StrataWorld,
    exc: &ExcavationWorld,
    key: PatchKey,
    x: u8,
    y: u8,
) -> Option<f64> {
    if x as usize >= PATCH_CELLS || y as usize >= PATCH_CELLS || exc.is_complete(key.hex) {
        return None;
    }
    let mut cache = exc.edit_shoulder_cache().lock().ok()?;
    cache.get(grid, relief, strata, exc, key, x, y)
}
/// Exact mesh centre path: same actual owning chart/stamp without invoking
/// the complete fan again at its own centre. The cached delta already uses
/// the fixed canonical chart-edge fade. Ordinary/foreign owners retain R8.
pub(crate) fn center_delta_for_cell(
    grid: &PlanetGrid,
    relief: &ReliefWorld,
    strata: &StrataWorld,
    exc: &ExcavationWorld,
    hex: HexId,
    x: i32,
    y: i32,
    dir: DVec3,
) -> Option<f64> {
    if exc.is_complete(hex)
        || exc.depth().changed_keys_in_hex(hex).next().is_none()
        || grid.hex_at_from(hex, dir) != hex
    {
        return None;
    }
    let (key, lx, ly) = local_key(hex, x, y)?;
    center_delta(grid, relief, strata, exc, key, lx, ly)
}
fn build_patch(
    grid: &PlanetGrid,
    relief: &ReliefWorld,
    strata: &StrataWorld,
    exc: &ExcavationWorld,
    key: PatchKey,
) -> Option<Option<Box<[f64]>>> {
    let n = PATCH_CELLS as i32;
    let gx = i32::from(key.x) * n;
    let gy = i32::from(key.y) * n;
    let halo = HALO_CELLS as i32;
    let mut sources = vec![f64::INFINITY; SIDE * SIDE];
    let mut base = vec![0.; PATCH_CELLS * PATCH_CELLS];
    let mut fade = vec![0.; PATCH_CELLS * PATCH_CELLS];
    let baseline = strata.baseline(grid, relief);
    let planes = edge_planes(grid, key.hex);
    let mut sources_present = false;
    for (yy, y) in (-halo..n + halo).enumerate() {
        for (xx, x) in (-halo..n + halo).enumerate() {
            let central = (0..n).contains(&x) && (0..n).contains(&y);
            let Some((cell_key, lx, ly)) = local_key(key.hex, gx + x, gy + y) else {
                continue;
            };
            // Empty halo patches/cells need no baseline generation: only actual
            // edited low columns are sources of this new derived shoulder.
            let state = exc.depth().cell_at(cell_key, lx, ly).ok()?;
            if !central && state.removed_mm == 0 {
                continue;
            }
            let dir = grid.from_local(key.hex, cell_center(gx + x, gy + y));
            if grid.hex_at_from(key.hex, dir) != key.hex {
                continue;
            }
            let (col, state) = exc
                .depth()
                .sample_column(cell_key, lx, ly, &baseline)
                .ok()?;
            let raw = col.remaining_mm(state);
            let depth = super::smooth_surface::macro_rounding_depth(
                strata,
                relief,
                dir,
                col.total_depth_mm(),
                raw,
            );
            if central {
                let i = y as usize * PATCH_CELLS + x as usize;
                base[i] = depth;
                fade[i] = fade_for(grid, &planes, dir);
            }
            if state.removed_mm != 0 {
                sources[yy * SIDE + xx] = depth;
                sources_present = true;
            }
        }
    }
    if !sources_present || !fade.iter().any(|&v| v > 0.) {
        return Some(None);
    }
    let a = coefficient(strata.max_column_depth_m(), HALO_CELLS)?;
    let envelope = squared_lower_envelope(&sources, SIDE, SIDE, a)?;
    let mut delta = vec![0.; base.len()];
    let mut populated = false;
    for y in 0..PATCH_CELLS {
        for x in 0..PATCH_CELLS {
            let i = y * PATCH_CELLS + x;
            let shape = retained_shape(
                base[i],
                envelope[(y + HALO_CELLS) * SIDE + x + HALO_CELLS],
                fade[i],
            )?;
            delta[i] = base[i] - shape;
            populated |= delta[i] > 1e-10;
        }
    }
    Some(populated.then(|| delta.into_boxed_slice()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e227_r9_exact_separable_parabola_matches_brute_force_and_empty_windows() {
        let (w, h) = (13, 11);
        let a = 0.03125;
        let mut src = vec![f64::INFINITY; w * h];
        // deterministic positive sources, including true zero edited cells,
        // and no candidates at entire rows/columns.
        for (i, p) in src.iter_mut().enumerate() {
            if (i * 37 + 11) % 17 == 0 {
                *p = ((i * 19) % 31) as f64 * 0.07;
            }
        }
        src[7 * w + 4] = 0.;
        let got = squared_lower_envelope(&src, w, h, a).unwrap();
        for y in 0..h {
            for x in 0..w {
                let mut expected = f64::INFINITY;
                for yy in 0..h {
                    for xx in 0..w {
                        let dx = x as f64 - xx as f64;
                        let dy = y as f64 - yy as f64;
                        expected = expected.min(src[yy * w + xx] + a * (dx * dx + dy * dy));
                    }
                }
                assert!(
                    (expected - got[y * w + x]).abs() < 1e-12,
                    "{x},{y}: {expected} vs {}",
                    got[y * w + x]
                );
            }
        }
        assert!(
            squared_lower_envelope(&vec![f64::INFINITY; w * h], w, h, a)
                .unwrap()
                .iter()
                .all(|v| v.is_infinite())
        );
        assert!(squared_lower_envelope(&[f64::NAN], 1, 1, a).is_none());
    }
    #[test]
    fn e227_r9_conservative_positive_residual_monotone_and_finite_halo() {
        let a = coefficient(24., 32).unwrap();
        assert_eq!(a * 32. * 32., 24.);
        let mut previous = 0.;
        for i in 0..=2400 {
            let base = i as f64 * 0.01;
            let v = retained_shape(base, 0.01, 1.).unwrap();
            assert!(
                v + 1e-12 >= previous
                    && v <= base
                    && v + 1e-12 >= base * MIN_RETAINED_RATIO
                    && base - v <= MAX_DROP_M + 1e-12
            );
            if base > 0. {
                assert!(v > 0.);
            } else {
                assert_eq!(v, 0.);
            }
            assert_eq!(retained_shape(base, f64::INFINITY, 1.).unwrap(), base);
            assert_eq!(retained_shape(base, 0., 0.).unwrap(), base);
            assert_eq!(retained_shape(base, 24., 1.).unwrap(), base);
            previous = v;
        }
    }
    #[test]
    fn e227_r9_moderate_edited_ring_shoulder_not_just_changed_normal() {
        let n = 128;
        let a = coefficient(24., 32).unwrap();
        let mut source = vec![f64::INFINITY; n * n];
        let mut base = vec![6.4; n * n];
        for y in 0..n {
            for x in 0..n {
                if (x as f64 - 64.).hypot(y as f64 - 64.) <= 20. {
                    source[y * n + x] = 5.6;
                    base[y * n + x] = 5.6;
                }
            }
        }
        let env = squared_lower_envelope(&source, n, n, a).unwrap();
        let shape = base
            .iter()
            .zip(env)
            .map(|(&b, l)| retained_shape(b, l, 1.).unwrap())
            .collect::<Vec<_>>();
        let row = 64 * n;
        let mut max_jump = 0_f64;
        let mut changed = 0;
        for x in 80..97 {
            max_jump = max_jump.max((shape[row + x + 1] - shape[row + x]).abs());
            if (shape[row + x] - base[row + x]).abs() > 1e-5 {
                changed += 1;
            }
            assert!(shape[row + x] <= base[row + x] + 1e-10);
        }
        assert!(
            changed >= 4 && max_jump < 0.32,
            "actual geometric center samples, jump {max_jump}, changed {changed}"
        );
    }
}
