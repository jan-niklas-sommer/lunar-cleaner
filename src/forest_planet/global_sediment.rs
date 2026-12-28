//! E258. Body-space material channels for the E244 stitched spherical meshes.
//! Use the original Earth point, never a camera-relative f32 mesh position.
use crate::terrain::ForestTerrain;
use bevy::math::DVec3;

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Smooth non-grid-aligned strata in metres. Three independent directions
// avoid longitude seams, polar stretching and phase resets on a rebase.
fn bands(p: DVec3) -> (f64, f64) {
    let a = p.dot(DVec3::new(0.61, -0.74, 0.28));
    let b = p.dot(DVec3::new(0.76, 0.40, -0.53));
    let c = p.dot(DVec3::new(0.29, 0.54, 0.79));
    let folds = (c * 0.41 + b * 0.11).sin();
    let bar = 0.5 + 0.29 * (a * 0.32 + folds).sin() + 0.21 * (b * 0.43 - c * 0.18).cos();
    let pockets = 0.5 + 0.27 * (b * 0.87 + 1.6 * folds).cos() + 0.23 * (c * 0.66 - a * 0.58).sin();
    (bar, pockets)
}

/// Same contract as shore_material: gravel, sand, clay/silt and litter.
/// Dry weight is one minus their sum. Height relative to the stored lake
/// sphere and the existing Earth normal suffice; no additional terrain probe.
pub fn sediment(terrain: &ForestTerrain, body: DVec3, normal: DVec3) -> [f32; 4] {
    let r = body.length();
    let depth = terrain.radius_m() + terrain.settings().lake_level_m - r;
    if depth <= -0.73 {
        return [0.; 4];
    }
    let up = body / r;
    let cos = normal.dot(up).clamp(0., 1.);
    let slope = (1. - cos * cos).sqrt() / cos.max(0.05);
    // Translate the local bank reach into a radial rise on this slope.
    // Avoid painting elevated, flat meadows as lake beds.
    let reach = (3.5 * slope).clamp(0.18, 0.73);
    let contact = 1. - smooth(0., reach, -depth);
    if contact <= 0. {
        return [0.; 4];
    }
    let (bar, pockets) = bands(up * terrain.radius_m());
    let deep = smooth(0.25, 1.65, depth);
    let fringe = 1. - smooth(0., 0.4, depth);
    let gravel = smooth(0.19, 0.79, 0.72 * bar + 0.28 * pockets);
    let litter = smooth(0.34, 0.86, pockets) * fringe;
    let coverage = contact * (1. - (1. - contact) * (1. - pockets) * 0.57);
    let raw = [
        (0.09 + 0.91 * gravel) * (1. - 0.82 * deep),
        (0.12 + 0.76 * (1. - gravel)) * (1. - 0.62 * fringe),
        0.06 + 0.92 * deep + 0.40 * fringe * (1. - gravel),
        0.92 * litter,
    ];
    let scale = coverage.min(1. - 4. * f32::EPSILON as f64) / raw.iter().sum::<f64>();
    raw.map(|v| (v * scale) as f32)
}

/// Linear RGBA. The existing clipped mesh defines all lake boundaries.
/// A water vertex lies on the hydrostatic sphere, not on the bed.
pub fn water_tint(terrain: &ForestTerrain, body: DVec3) -> [f32; 4] {
    let bed = terrain.ground_radius_m(body).expect("finite water vertex");
    water_tint_at_elevation(terrain, bed - terrain.radius_m())
}

/// Fast path for SurfaceVertex, which already carries its support elevation.
pub fn water_tint_at_elevation(terrain: &ForestTerrain, elevation_m: f64) -> [f32; 4] {
    let depth = terrain.settings().lake_level_m - elevation_m;
    // Keep a clear mineral tint in a shallow pool, not just in deep lakes.
    // Zero alpha at the *clipped* line, then a soft knee before the first
    // full metre. The bed stays visible in both lighting conditions.
    let t = smooth(0., 2.15, depth) as f32;
    let alpha = (0.42 * smooth(0., 0.32, depth) + 0.30 * smooth(0., 1.65, depth)) as f32;
    [0.045 - 0.026 * t, 0.40 - 0.23 * t, 0.41 - 0.16 * t, alpha]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        preview_streaming_mesh::{ChunkMeshSpec, LocalFrame, build_chunk_mesh},
        streaming::{ChunkEdge, ChunkGrid, ChunkId, ChunkLod},
    };

    #[test]
    fn lake_tint_starts_clear_and_retains_bed_visibility() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let level = t.settings().lake_level_m;
        let at = |depth| water_tint_at_elevation(&t, level - depth);
        assert_eq!(at(-0.2)[3], 0.);
        assert_eq!(at(0.)[3], 0.);
        assert!(at(0.20)[3] > 0.20 && at(0.20)[3] < 0.40);
        let mut prev = at(0.);
        for i in 1..=600 {
            let tint = at(i as f64 / 100.);
            assert!(tint[3] >= prev[3] && tint[3] < 0.75);
            assert!(tint[0] <= prev[0] && tint[2] <= prev[2]);
            prev = tint;
        }
    }

    #[test]
    fn stitched_cube_edge_keeps_bed_and_water_across_lods() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let id = ChunkId(1119);
        let edge = ChunkEdge::UMax;
        let other = grid.neighbor(id, edge).unwrap();
        let opposite = grid.reciprocal_edge(id, other).unwrap();
        assert_ne!(
            grid.cell_coords(id).unwrap().0,
            grid.cell_coords(other).unwrap().0
        );
        let build = |id, lod, n, edges| {
            build_chunk_mesh(
                &terrain,
                grid,
                ChunkMeshSpec::new(id, grid, lod, n, edges).unwrap(),
            )
            .unwrap()
        };
        let far = build(other, ChunkLod::Far, 8, [8; 4]);
        for (lod, n) in [(ChunkLod::Near, 32), (ChunkLod::Mid, 16)] {
            let fine = build(id, lod, n, [n, 8, n, n]);
            let mut wet = 0;
            let mut dry = 0;
            for &i in fine.edge(edge) {
                let v = fine.earth.vertices[i as usize];
                let neighbor = far
                    .edge(opposite)
                    .iter()
                    .map(|&j| far.earth.vertices[j as usize])
                    .find(|other| v.body_position.distance(other.body_position) < 1e-8)
                    .unwrap();
                let channels = sediment(&terrain, v.body_position, v.body_normal);
                assert_eq!(
                    channels,
                    sediment(&terrain, neighbor.body_position, neighbor.body_normal)
                );
                assert!(channels.iter().all(|c| c.is_finite() && *c >= 0.));
                assert!(channels.iter().sum::<f32>() <= 1.);
                if channels == [0.; 4] {
                    dry += 1;
                }
                if v.water_kind == crate::terrain::WaterKind::Lake {
                    wet += 1;
                    assert!(channels.iter().sum::<f32>() > 0.999);
                }
            }
            assert!(wet > 0 && dry > 0);
            let mut shared = 0;
            for v in &fine.water.vertices {
                if let Some(other) = far
                    .water
                    .vertices
                    .iter()
                    .find(|q| v.body_position.distance(q.body_position) < 1e-8)
                {
                    let tint = water_tint(&terrain, v.body_position);
                    assert_eq!(tint, water_tint(&terrain, other.body_position));
                    assert_eq!(
                        tint,
                        water_tint_at_elevation(&terrain, v.support_elevation_m)
                    );
                    shared += 1;
                }
            }
            // Shared interior lake vertices plus the clipped shoreline.
            assert_eq!(shared, wet + 1);
        }
    }

    #[test]
    fn seed42_reed_cove_rebase_preserves_sediment() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        // ShorePlant 19791903 in cell 302. A strip from land to deep water.
        let reed = DVec3::new(1542.9490385231443, -279.4715503188915, -1241.6191172360504);
        let heading = DVec3::new(
            -0.2352200173197276,
            0.8438649700136848,
            -0.48224833419713337,
        );
        let shifted = reed + heading * 140.;
        let frame = LocalFrame::from_radial(shifted, shifted.normalize()).unwrap();
        let mut last_alpha = 0.;
        for metres in [-4., 0., 1., 3., 10., 30.] {
            let s = t.sample(reed + heading * metres).unwrap();
            let body = s.ground_position();
            let restored = frame.local_to_body(frame.body_to_local(body));
            let w = sediment(&t, body, s.normal);
            assert_eq!(w, sediment(&t, restored, s.normal));
            if metres < 0. {
                assert_eq!(w, [0.; 4]);
            }
            if metres == 0. {
                assert!(w.iter().sum::<f32>() > 0.);
            }
            if metres >= 10. {
                assert!(w[2] > 0.5);
            }
            let tint = water_tint_at_elevation(&t, s.elevation_m);
            assert!(tint[3] >= last_alpha);
            last_alpha = tint[3];
        }
        assert!(last_alpha > 0.6);
    }
}
