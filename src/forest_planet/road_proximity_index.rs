//! E343: amortise the exact road query over a cap of snow vertices. The
//! immutable layout owns the geometry; nothing is persisted per world/LOD.
use super::{DVec3, ForestLayout, RoadProximity, distance_to_arc, unit};
use std::f64::consts::PI;

/// Broad-phase arithmetic only. The canonical cap predicate uses a 1e-12
/// dot-product tolerance; on unit vectors this adds at most sqrt(2e-12)
/// to the chord. The remaining slack covers normalized-vector roundoff.
/// This is dimensionless, not a road width or a gameplay tolerance.
const PREFILTER_CHORD_PAD: f64 = 2.0e-6;

fn chord(radians: f64) -> f64 {
    2.0 * (radians.min(PI) * 0.5).sin()
}

struct Entry {
    index: usize,
    /// Same expression as the point query, constant across all vertices.
    min_dot: f64,
}

/// Short-lived, borrowed query at ONE fixed metric margin. Never cache this
/// against positions from a different world. Directions outside its cap
/// automatically use the original full query rather than dropping roads.
pub struct RoadsInCap<'a> {
    layout: &'a ForestLayout,
    extra_m: f64,
    center: Option<DVec3>,
    cap_chord_squared: f64,
    entries: Vec<Entry>,
}

impl ForestLayout {
    pub fn roads_in_cap(&self, center: DVec3, angular_radius: f64, extra_m: f64) -> RoadsInCap<'_> {
        let center = unit(center).filter(|_| {
            angular_radius.is_finite()
                && angular_radius >= 0.0
                && extra_m.is_finite()
                && extra_m >= 0.0
        });
        let cap = chord(angular_radius);
        let mut entries = Vec::new();
        if let Some(c) = center {
            // A candidate is rejected only when its angular cap (minor arc +
            // half width + caller margin) cannot meet the chunk's sphere cap.
            // Compare Euclidean chords, so no cube-face charts or pole cases.
            // The immutable layout index already encloses each road's full
            // intrinsic influence cap. Add this query's angular margin and
            // retain the previous exact candidate filter below. Exceptional
            // domains still fall back to the full ordered source list.
            for index in self.road_candidates(c, angular_radius + extra_m / self.radius_m) {
                let road = &self.roads[index];
                let (r, half_arc) = self.road_caps[index];
                let reach = ((road.half_width_m + extra_m) / self.radius_m + half_arc).min(PI);
                let separation = cap + chord(reach) + PREFILTER_CHORD_PAD;
                if c.distance_squared(r) > separation * separation {
                    continue;
                }
                entries.push(Entry {
                    index,
                    min_dot: reach.cos() - 1e-12,
                });
            }
        }
        RoadsInCap {
            layout: self,
            extra_m,
            center,
            cap_chord_squared: cap * cap,
            entries,
        }
    }
}

impl RoadsInCap<'_> {
    pub fn road_near(&self, direction: DVec3) -> Option<RoadProximity> {
        let q = unit(direction)?;
        let Some(center) = self.center else {
            return self.layout.road_near(direction, self.extra_m);
        };
        if q.distance_squared(center) > self.cap_chord_squared {
            // Handles border roundoff, invalid bounds from callers and
            // overshooting refinement vertices without a false negative.
            return self.layout.road_near(direction, self.extra_m);
        }
        let mut best: Option<(f64, RoadProximity)> = None;
        for entry in &self.entries {
            let road = &self.layout.roads[entry.index];
            if q.dot(self.layout.road_caps[entry.index].0) < entry.min_dot {
                continue;
            }
            // Narrow phase: same units, arithmetic order and RoadId tie break
            // as ForestLayout::road_near. Never rank by center or cap distance.
            let d = distance_to_arc(q, road.start, road.end) * self.layout.radius_m;
            let edge = d - road.half_width_m;
            if edge <= self.extra_m
                && best
                    .as_ref()
                    .is_none_or(|(old, b)| edge < *old || (edge == *old && road.id < b.road))
            {
                best = Some((
                    edge,
                    RoadProximity {
                        road: road.id,
                        kind: road.kind,
                        centerline_distance_m: d,
                        half_width_m: road.half_width_m,
                    },
                ));
            }
        }
        best.map(|(_, hit)| hit)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        ForestLayoutSettings, ForestTerrain, RoadId, arc_angle, offset, point_on_arc,
    };
    use super::*;

    #[test]
    fn actual_roads_match_full_query_at_junctions_edges_seams_and_poles() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let n = layout.roads.len();
        assert!(n > 1);
        let seam = layout
            .roads
            .iter()
            .find(|r| super::super::face_uv(r.start).0 != super::super::face_uv(r.end).0)
            .expect("fixture contains a real cube-face crossing");
        for road in layout
            .roads
            .iter()
            .step_by((n / 20).max(1))
            .chain(std::iter::once(seam))
        {
            let mid = point_on_arc(road.start, road.end, 0.5);
            let across = road.start.cross(road.end).normalize();
            for extra in [0.0, 0.45, 80., f64::MAX] {
                let cap = arc_angle(mid, road.start) + 0.001;
                let local = layout.roads_in_cap(mid, cap, extra);
                if extra == 0.45 {
                    assert!(local.entries.len() < n);
                }
                for q in [
                    mid,
                    mid * 1234.,
                    road.start,
                    road.end,
                    offset(
                        mid,
                        across,
                        road.half_width_m + extra.min(80.),
                        layout.radius_m,
                    ),
                    -mid,
                    DVec3::Y,
                    DVec3::NEG_Y,
                    DVec3::ZERO,
                    DVec3::splat(f64::NAN),
                ] {
                    assert_eq!(local.road_near(q), layout.road_near(q, extra));
                }
            }
        }
        for (c, a, e) in [
            (DVec3::Y, PI, 0.45),
            (DVec3::Y, 0., 0.),
            (DVec3::ZERO, 0.2, 0.45),
            (DVec3::X, -1., 0.45),
            (DVec3::X, f64::NAN, 0.45),
            (DVec3::X, 0.2, -1.),
        ] {
            let local = layout.roads_in_cap(c, a, e);
            for q in [seam.start, seam.end, DVec3::Y, DVec3::NEG_Y] {
                assert_eq!(local.road_near(q), layout.road_near(q, e));
            }
        }
        // Identical arcs in reverse ID order make tie resolution observable.
        let mut layout = layout;
        let mut first = layout.roads[0];
        let mut second = first;
        first.id = RoadId(12);
        second.id = RoadId(3);
        layout.road_caps = vec![layout.road_caps[0]; 2];
        layout.roads = vec![first, second];
        let mid = point_on_arc(first.start, first.end, 0.5);
        let local = layout.roads_in_cap(mid, 0.05, 0.);
        assert_eq!(local.road_near(mid), layout.road_near(mid, 0.));
        assert_eq!(local.road_near(mid).unwrap().road, second.id);
    }
}

// Cache-only import, isolated from the frozen physical generation recipe.
#[path = "world_design/imported_layout.rs"]
mod imported_layout;
