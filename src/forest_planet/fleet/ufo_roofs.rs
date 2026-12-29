//! Candidate points only identify vertical columns. The propagated scene and
//! the canonical ground witness still decide the first hit in every column.
use super::*;
use bevy::{
    camera::primitives::Aabb,
    mesh::{Indices, PrimitiveTopology},
};

// Bounds on the search, independent of the heat budget and footprint.
const SAMPLES_PER_MESH: usize = 96;
const RAYS_PER_BUILDING: usize = 3;

#[derive(Clone, Copy)]
struct Spot {
    offset: DVec3,
    depth: f64,
    projected_area: f64,
    fresh: bool,
}

impl Spot {
    fn rank(&self, other: &Self) -> std::cmp::Ordering {
        self.fresh
            .cmp(&other.fresh)
            .then_with(|| self.projected_area.total_cmp(&other.projected_area))
            .then_with(|| other.depth.total_cmp(&self.depth))
    }
}

/// Vertices relative to the lens. Projecting onto its tangent plane also
/// handles a roof edge inside the beam whose triangle centre is outside.
fn column([a, b, c]: [DVec3; 3], down: DVec3, radius: f64) -> Option<Spot> {
    let normal = (b - a).cross(c - a);
    let face = normal.dot(down);
    if !face.is_finite() || face.abs() <= f64::EPSILON {
        return None;
    }
    let [u, v, w] = [a, b, c].map(|p| p.reject_from_normalized(down));
    let middle = (u + v + w) / 3.;
    let offset = if middle.length_squared() < radius * radius {
        middle
    } else {
        // Find the closest point of the projected triangle to the beam axis.
        // Move strictly into its interior to avoid shared-edge tie breaks.
        let mut inside = true;
        let mut nearest = u;
        for (start, end) in [(u, v), (v, w), (w, u)] {
            inside &= start.cross(end).dot(down) * face >= 0.;
            let edge = end - start;
            let t = (-start.dot(edge) / edge.length_squared()).clamp(0., 1.);
            let point = start + t * edge;
            if point.length_squared() < nearest.length_squared() {
                nearest = point;
            }
        }
        if inside {
            nearest = DVec3::ZERO;
        }
        let margin = radius - nearest.length();
        if margin <= 0. {
            return None;
        }
        nearest.lerp(middle, (0.5 * margin / nearest.distance(middle)).min(0.5))
    };
    let depth = (a - offset).dot(normal) / face;
    (depth.is_finite() && depth > 0.).then_some(Spot {
        offset,
        depth,
        projected_area: face.abs(),
        fresh: false,
    })
}

impl Scene<'_, '_, '_> {
    pub(super) fn ufo_roofs(&self, play: &dyn FleetAuthority, center: DVec3, radius: f64) -> Vec<Pick> {
        let Some(bridge) = self.world.get_resource::<GlobalDecorBridge>() else {
            return Vec::new();
        };
        let decor = bridge.decor();
        let sources = decor.residents().filter_map(|r| {
            let id = r.id();
            if !matches!(id, DecorId::Building(_)) {
                return None;
            }
            let presence = decor.presence(id)?;
            Some((id, presence.root, presence.active_frost?))
        });
        self.pick_ufo_roofs(play, center, radius, sources)
    }

    pub(super) fn pick_ufo_roofs(
        &self,
        play: &dyn FleetAuthority,
        center: DVec3,
        radius: f64,
        sources: impl Iterator<Item = (DecorId, Entity, Entity)>,
    ) -> Vec<Pick> {
        let mut picks = Vec::new();
        let Some(down) = (-center).try_normalize() else {
            return picks;
        };
        if !radius.is_finite() || radius <= 0. {
            return picks;
        }
        let meshes = self.world.resource::<Assets<Mesh>>();
        let mut nodes = Vec::new();
        let mut seen = BTreeSet::new();
        for (id, building, shell) in sources {
            if !matches!(id, DecorId::Building(_)) || seen.contains(&id) {
                continue;
            }
            let Some(pose) = self.world.get::<DecorBodyPose>(building) else {
                continue;
            };
            // Keep at most one suggestion in each octant of the building's
            // horizontal plane. A chimney cannot monopolise the ray budget.
            let mut sectors: [Option<Spot>; 8] = [None; 8];
            nodes.push(shell);
            while let Some(e) = nodes.pop() {
                if let Some(children) = self.world.get::<Children>(e) {
                    nodes.extend(children.iter());
                }
                if !matches!(self.world.get::<SceneContactTag>(e),
                    Some(SceneContactTag::SnowSurface(t) | SceneContactTag::ShaderVertexAlpha(t))
                    if *t == e.to_bits())
                {
                    continue;
                }
                let Some(tr) = self.world.get::<GlobalTransform>(e) else {
                    continue;
                };
                // Conservative world-space sphere of the published mesh box.
                // Imported scenes without bounds still use the real triangles.
                if let Some(bounds) = self.world.get::<Aabb>(e) {
                    let p = tr.transform_point(bounds.center.into());
                    let rel = self.frame.local_to_body(p.as_dvec3()) - center;
                    let axes = tr.affine().matrix3;
                    let half = bounds.half_extents;
                    let extent = f64::from(
                        axes.x_axis.length() * half.x
                            + axes.y_axis.length() * half.y
                            + axes.z_axis.length() * half.z,
                    );
                    if rel.dot(down) + extent <= 0.
                        || rel.reject_from_normalized(down).length_squared()
                            > (radius + extent).powi(2)
                    {
                        continue;
                    }
                }
                let Ok(geometry) = active_geometry(self.world, e) else {
                    continue;
                };
                if geometry.id != id
                    || geometry.root != building
                    || geometry.scene != shell
                    || geometry.surface != ObjectSurface::BuildingShell
                {
                    continue;
                }
                let Some(mesh) = self.world.get::<Mesh3d>(e).and_then(|h| meshes.get(&h.0)) else {
                    continue;
                };
                if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
                    continue;
                }
                let Ok(VertexAttributeValues::Float32x3(vertices)) =
                    mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    continue;
                };
                let Ok(indices) = mesh.try_indices_option() else {
                    continue;
                };
                let vertex = |i: usize| -> Option<DVec3> {
                    let index = match indices {
                        Some(Indices::U16(v)) => usize::from(*v.get(i)?),
                        Some(Indices::U32(v)) => *v.get(i)? as usize,
                        None => i,
                    };
                    let pos = tr.transform_point(Vec3::from_array(*vertices.get(index)?));
                    Some(self.frame.local_to_body(pos.as_dvec3()) - center)
                };
                let count = indices.map_or(vertices.len(), |v| v.len()) / 3;
                for i in (0..count).step_by(count.div_ceil(SAMPLES_PER_MESH).max(1)) {
                    let j = 3 * i;
                    let (Some(a), Some(b), Some(c)) = (vertex(j), vertex(j + 1), vertex(j + 2))
                    else {
                        continue;
                    };
                    let Some(mut spot) = column([a, b, c], down, radius) else {
                        continue;
                    };
                    let point = center + spot.offset + down * spot.depth;
                    let d = point - pose.origin;
                    let local = DVec3::new(d.dot(pose.x), d.dot(pose.y), d.dot(pose.z));
                    let sector = usize::from(local.x > 0.)
                        | (usize::from(local.z > 0.) << 1)
                        | (usize::from(local.x.abs() > local.z.abs()) << 2);
                    // Skip potentially long mark lists when this triangle
                    // could not beat the current suggestion even at full cover.
                    spot.fresh = true;
                    if sectors[sector].is_some_and(|old| !spot.rank(&old).is_gt()) {
                        continue;
                    }
                    // Live coordinates only rank suggestions. On deformed snow
                    // the winning triangle is remapped by trace to the rest site.
                    let hint = ObjectFrostSite {
                        id,
                        surface: ObjectSurface::BuildingShell,
                        body_point: point,
                        object_point_m: local.as_vec3(),
                        model_point: local / pose.scale.as_dvec3(),
                    };
                    spot.fresh = play.object_marks().coverage_at(&hint).is_some_and(|x| x > 0.);
                    if sectors[sector].is_none_or(|old| spot.rank(&old).is_gt()) {
                        sectors[sector] = Some(spot);
                    }
                }
            }

            let mut spots: Vec<_> = sectors.into_iter().flatten().collect();
            spots.sort_unstable_by(|a, b| b.rank(a));
            let mut best = None;
            for spot in spots.into_iter().take(RAYS_PER_BUILDING) {
                let origin = center + spot.offset;
                let reach = spot.depth + SNOW_M;
                let mut pick = match self.trace(play, origin, down, reach) {
                    Ok(pick) => pick,
                    Err(_) => {
                        // Fail closed on incomplete scene data. This sentinel
                        // can block a ground award but can never authorize heat.
                        if let Some(ray) = self.ray(origin, down, reach) {
                            best.get_or_insert(Pick {
                                ray,
                                witness: GroundWitness::Unknown,
                                hit: Hit::End(origin),
                            });
                        }
                        continue;
                    }
                };
                match pick.hit {
                    Hit::Object(h) if h.site.id == id && h.geometry.root == building => {
                        best = Some(pick);
                        if play
                            .object_marks()
                            .coverage_at(&h.site)
                            .is_some_and(|x| x > 0.)
                        {
                            break;
                        }
                        // A bare roof still blocks the underlying ground.
                    }
                    Hit::Object(h) => {
                        // A different roof is considered in its own pass.
                        pick.hit = Hit::End(h.live_body_point);
                        best.get_or_insert(pick);
                    }
                    // trace shortens to the rounded f32 ray limit. Its exact
                    // miss endpoint is not a blocker even if that is < reach.
                    Hit::End(point)
                        if point != origin + down * f64::from(pick.ray.reach_m()).min(reach) =>
                    {
                        best.get_or_insert(pick);
                    }
                    _ => {}
                }
            }
            if let Some(pick) = best {
                seen.insert(id);
                picks.push(pick);
            }
        }
        picks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn off_axis_column_clips_the_roof_edge_to_the_lens_disc() {
        let tri = [
            DVec3::new(1., -4., -1.),
            DVec3::new(8., -6., 0.),
            DVec3::new(1., -4., 1.),
        ];
        let down = -DVec3::Y;
        let spot = column(tri, down, 2.).unwrap();
        assert!(spot.offset.length() < 2. && spot.offset.x > 1.);
        assert!(spot.offset.dot(down).abs() < 1e-10);
        assert!(spot.depth > 4. && spot.depth < 6.);
        assert!(column(tri, down, 0.9).is_none());
        assert!(column(tri, -down, 2.).is_none());
    }
}
