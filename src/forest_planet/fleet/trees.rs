//! Suggestions from the published tree snow mesh. The shared vehicle picker
//! tests occlusion and resolves the actual contact after ranking these points.
use super::*;
use crate::{
    global_object_frost::{VegetationFrostAttachment, object_site_at_mesh_point},
    preview_snow_coverage::SNOW_DISCARD_ALPHA,
};
use bevy::{
    camera::primitives::Aabb,
    mesh::{Indices, PrimitiveTopology},
};

// A cap may contain tens of thousands of vertices. Sample across the whole
// index buffer, including lower deposits and refined patches near old hits.
const TRIANGLES_PER_CAP: usize = 64;

fn visible_point([a, b, c]: [Vec3; 3], alpha: Vec3) -> Option<Vec3> {
    if !alpha.is_finite()
        || alpha.min_element() < 0.
        || alpha.max_element() > 1.
        || alpha.max_element() <= SNOW_DISCARD_ALPHA
        || (b - a).cross(c - a).length_squared() <= f32::EPSILON.powi(2)
    {
        return None;
    }
    // Generated cap alpha is binary at a vertex. On a partly melted face
    // favour live corners, but stay inside the triangle and interpolate the
    // exact coverage at the same barycentric point as the position.
    let weights = Vec3::ONE + 3. * alpha;
    let weights = weights / weights.element_sum();
    let point = a * weights.x + b * weights.y + c * weights.z;
    (point.is_finite() && alpha.dot(weights) > SNOW_DISCARD_ALPHA).then_some(point)
}

impl Scene<'_, '_, '_> {
    pub(super) fn tree_points(
        &self,
        play: &dyn FleetAuthority,
        p: &VehicleProfile,
        head: Mount,
        tracker: &Tracker,
        caps: impl Iterator<Item = Entity>,
    ) -> Vec<(DecorId, DVec3)> {
        let meshes = self.world.resource::<Assets<Mesh>>();
        let pivot = self.frame.body_to_local(head.pivot).as_vec3();
        let mut points = Vec::new();
        for entity in caps {
            let Some(cap) = self.world.get::<VegetationFrostAttachment>(entity) else {
                continue;
            };
            if cap.produced_frame != self.frame
                || !matches!(cap.id, DecorId::Vegetation(_))
                || !matches!(self.world.get::<SceneContactTag>(entity),
                    Some(SceneContactTag::ShaderVertexAlpha(token)) if *token == entity.to_bits())
            {
                continue;
            }
            let Some(tr) = self.world.get::<GlobalTransform>(entity) else {
                continue;
            };
            // GlobalVegetationCaps publishes a conservative box spanning the
            // unthawed and collapsed vertices. Cap transforms have unit scale.
            if let Some(bounds) = self.world.get::<Aabb>(entity) {
                let center = tr.transform_point(bounds.center.into());
                let reach = p.aim_m as f32 + bounds.half_extents.length();
                if pivot.distance_squared(center) > reach * reach {
                    continue;
                }
            }
            let Ok(geometry) = active_geometry(self.world, entity) else {
                continue;
            };
            if geometry.id != cap.id
                || geometry.scene != cap.source_scene
                || geometry.surface != ObjectSurface::VegetationSnow
            {
                continue;
            }
            // Validate the active root and published transform once, outside
            // the sample loop. This read creates no heat or contact.
            let Some(pose) = self.world.get::<DecorBodyPose>(geometry.root) else {
                continue;
            };
            let Ok(anchor) = object_site_at_mesh_point(self.world, entity, self.frame, Vec3::ZERO)
            else {
                continue;
            };
            let Some(mesh) = self
                .world
                .get::<Mesh3d>(entity)
                .and_then(|h| meshes.get(&h.0))
            else {
                continue;
            };
            let (
                Ok(VertexAttributeValues::Float32x3(vertices)),
                Ok(VertexAttributeValues::Float32x4(colors)),
                Ok(indices),
            ) = (
                mesh.try_attribute(Mesh::ATTRIBUTE_POSITION),
                mesh.try_attribute(Mesh::ATTRIBUTE_COLOR),
                mesh.try_indices_option(),
            )
            else {
                continue;
            };
            let len = indices.map_or(vertices.len(), |i| i.len());
            if mesh.primitive_topology() != PrimitiveTopology::TriangleList
                || colors.len() != vertices.len()
                || len == 0
                || len % 3 != 0
            {
                continue;
            }
            let vertex = |i: usize| {
                let k = match indices {
                    Some(Indices::U32(v)) => *v.get(i)? as usize,
                    Some(Indices::U16(v)) => usize::from(*v.get(i)?),
                    None => i,
                };
                Some((Vec3::from_array(*vertices.get(k)?), colors.get(k)?[3]))
            };
            // One high point per quadrant and one lower branch. Do not let a
            // dense, partly exposed crown crowd out all lower targets.
            let mut crown: [Option<(f32, DVec3)>; 4] = [None; 4];
            let mut low: Option<(f32, DVec3)> = None;
            let count = len / 3;
            let samples = count.min(TRIANGLES_PER_CAP);
            for sample in 0..samples {
                let i = 3 * ((2 * sample + 1) * count / (2 * samples));
                let (Some((a, x)), Some((b, y)), Some((c, z))) =
                    (vertex(i), vertex(i + 1), vertex(i + 2))
                else {
                    continue;
                };
                let Some(local) = visible_point([a, b, c], Vec3::new(x, y, z)) else {
                    continue;
                };
                // The shared cap mesh is already in object-aligned metres.
                // Applying the tree model's authored scale again would miss.
                let bin = usize::from(local.x >= 0.) | (usize::from(local.z >= 0.) << 1);
                let higher = crown[bin].is_none_or(|(y, _)| local.y > y);
                let lower = low.is_none_or(|(y, _)| local.y < y);
                if !higher && !lower {
                    continue;
                }
                let body = self
                    .frame
                    .local_to_body(tr.transform_point(local).as_dvec3());
                if !head.within(p, body) || tracker.skip(body, p) {
                    continue;
                }
                // Project the published position back onto the shared body
                // axes, exactly as the live contact resolver does.
                let d = body - pose.origin;
                let metres = DVec3::new(d.dot(pose.x), d.dot(pose.y), d.dot(pose.z));
                let site = ObjectFrostSite {
                    body_point: body,
                    object_point_m: metres.as_vec3(),
                    model_point: metres / pose.scale.as_dvec3(),
                    ..anchor
                };
                if !play.object_marks().coverage_at(&site).is_some_and(|x| x > 0.) {
                    continue;
                }
                if higher {
                    crown[bin] = Some((local.y, site.body_point));
                }
                if lower {
                    low = Some((local.y, site.body_point));
                }
            }
            if crown.contains(&low) {
                low = None;
            }
            crown.sort_by(|a, b| {
                let height = |v: &Option<(f32, DVec3)>| v.map_or(f32::NEG_INFINITY, |(y, _)| y);
                height(b).total_cmp(&height(a))
            });
            points.extend(
                crown
                    .into_iter()
                    .flatten()
                    .chain(low)
                    .map(|(_, q)| (cap.id, q)),
            );
        }
        // Query iteration order can change when a different LOD is loaded.
        // Stable identity order preserves the vertical preference per tree.
        points.sort_by_key(|(id, _)| *id);
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_suggestions_require_visible_triangle_coverage() {
        let tri = [Vec3::ZERO, Vec3::X, Vec3::Z];
        assert!(visible_point(tri, Vec3::splat(SNOW_DISCARD_ALPHA)).is_none());
        assert!(visible_point(tri, Vec3::NAN).is_none());
        assert!(visible_point([Vec3::ZERO; 3], Vec3::ONE).is_none());
        let patch = visible_point(tri, Vec3::Y).unwrap();
        assert!(patch.x > 0.5 && patch.z > 0. && patch.x + patch.z < 1.);
    }
}
