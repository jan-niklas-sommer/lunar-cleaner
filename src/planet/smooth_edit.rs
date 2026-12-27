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
