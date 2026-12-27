//! E227-R6: opt-in diagnosis of the actual submitted basin geometry. This
//! module is deliberately read-only; it is not a second renderer or terrain
//! provider and never changes gameplay, ownership, or a mesh.
use super::{
    grid::PlanetGrid,
    ice::IceWorld,
    patch::PatchKey,
    surface_query::{self, DepthSurface},
    volume_view::{
        VolumeFieldVisible, VolumeFineVisible, VolumeMaterial, review_patch_publication,
    },
};
use crate::{
    session::types::HexId,
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    math::DVec3,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

const LIMIT: f64 = 38.;
const TEAL: [(u32, u32); 8] = [
    (481, 254),
    (505, 280),
    (608, 385),
    (643, 420),
    (673, 450),
    (701, 480),
    (737, 515),
    (759, 537),
];
const WEDGE: [(u32, u32); 7] = [
    (638, 100),
    (655, 64),
    (676, 107),
    (734, 42),
    (660, 161),
    (618, 156),
    (422, 180),
];

#[derive(Debug)]
struct Hit {
    distance: f64,
    entity: Entity,
    name: String,
    terrain: bool,
    patch: Option<PatchKey>,
    field: Option<HexId>,
    selected_hex: Option<f32>,
    triangle: usize,
    packed_material: Option<[f32; 3]>,
    border_m: Option<f64>,
    radial_span_m: f64,
    max_edge_m: f64,
    normal_radial: f64,
}

// Match front-face rejection in the existing E99 CPU review. This is a
// submitted-geometry witness, not a reconstruction of transparent blending.
fn ray_triangle(from: DVec3, ray: DVec3, [a, b, c]: [DVec3; 3]) -> Option<(f64, f64, f64)> {
    let e1 = b - a;
    let e2 = c - a;
    let p = ray.cross(e2);
    let det = e1.dot(p);
    if det <= 1e-12 {
        return None;
    }
    let off = from - a;
    let u = off.dot(p) / det;
    if !(-1e-8..=1. + 1e-8).contains(&u) {
        return None;
    }
    let q = off.cross(e1);
    let v = ray.dot(q) / det;
    let t = e2.dot(q) / det;
    (v >= -1e-8 && u + v <= 1. + 1e-8 && t > 1e-6 && t <= LIMIT).then_some((t, u, v))
}

fn chart_normal(grid: &PlanetGrid) -> DVec3 {
    (grid.center(HexId(881)) - grid.center(HexId(899))).normalize()
}

/// Call on the same mature mixed-basin review state as the screenshot, after
/// the actual transforms/visibility have propagated. No ordinary frame
/// invokes it; the outer review caller owns the one-shot frame gate.
pub(crate) fn trace_native_basin(world: &mut World, frame: u32, case: &str) {
    if std::env::var("EISPLANET_E227_R6_TRACE").as_deref() != Ok("1")
        || std::env::var_os("EISPLANET_REVIEW_PNG").is_none()
        || !case.starts_with("volume:mixed:e227-basin-")
    {
        return;
    }
    let mut camera_query =
        world.query_filtered::<(&Camera, &GlobalTransform, &Transform), With<MainCamera>>();
    let Ok((camera, global, local)) = camera_query.single(world) else {
        warn!("REVIEW E227 R6 missing main camera, not proof");
        return;
    };
    let Some(size) = camera.logical_viewport_size() else {
        warn!("REVIEW E227 R6 missing native viewport, not proof");
        return;
    };
    let global = *global;
    let local_eye = local.translation.as_dvec3();
    let mut samples = WEDGE.to_vec();
    for (x, y) in TEAL {
        samples.extend([(x - 8, y), (x, y), (x + 8, y)]);
    }
    let rays = samples
        .into_iter()
        .filter_map(|(x, y)| {
            camera
                .viewport_to_world(
                    &global,
                    Vec2::new(
                        (x as f32 + 0.5) * size.x / 1280.,
                        (y as f32 + 0.5) * size.y / 720.,
                    ),
                )
                .ok()
                .map(|r| ((x, y), r.origin.as_dvec3(), (*r.direction).as_dvec3()))
        })
        .collect::<Vec<_>>();
    let Some(origin) = world.get_resource::<WorldOrigin>().map(|o| o.0) else {
        warn!("REVIEW E227 R6 missing world origin, not proof");
        return;
    };
    let eye = global.translation().as_dvec3() + origin;
    let mut q = world.query::<(
        Entity,
        &Mesh3d,
        &GlobalTransform,
        &Visibility,
        Option<&InheritedVisibility>,
        Option<&Name>,
        Option<&VolumeFineVisible>,
        Option<&VolumeFieldVisible>,
        Option<&MeshMaterial3d<VolumeMaterial>>,
    )>();
    let mut raw = Vec::new();
    let (mut hidden, mut unsupported) = (0usize, 0usize);
    for (e, mesh, t, vis, inherited, name, fine, field, material) in q.iter(world) {
        let terrain = material.is_some() || fine.is_some() || field.is_some();
        if *vis == Visibility::Hidden || inherited.is_some_and(|v| !v.get()) {
            hidden += usize::from(terrain);
            continue;
        }
        // Identical conservative field-anchor rejection used by the E99
        // witness, with the longer R6 ray limit; don't cull other props.
        if terrain
            && t.translation()
                .as_dvec3()
                .distance(global.translation().as_dvec3())
                > LIMIT + 120.
        {
            continue;
        }
        raw.push((
            e,
            mesh.0.clone(),
            *t,
            name.map(|n| n.as_str().to_string()).unwrap_or_default(),
            terrain,
            fine.map(|f| f.key),
            field.map(|f| f.hex),
            material.map(|m| m.0.clone()),
        ));
    }
    let (Some(assets), Some(grid), Some(volume)) = (
        world.get_resource::<Assets<Mesh>>(),
        world.get_resource::<PlanetGrid>(),
        world.get_resource::<IceWorld>().and_then(IceWorld::volume),
    ) else {
        warn!("REVIEW E227 R6 missing mesh/volume/grid resources, not proof");
        return;
    };
    if grid.len() <= 899 {
        warn!("REVIEW E227 R6 different grid, archived sample IDs invalid");
        return;
    }
    let materials = world.get_resource::<Assets<VolumeMaterial>>();
    let physical = DepthSurface::new(grid, volume);
    let plane = chart_normal(grid);
    let mut hits: Vec<Vec<Hit>> = (0..rays.len()).map(|_| Vec::new()).collect();
    info!(
        "REVIEW E227 R6 scene={case} frame={frame} rays={} eye={eye:?} local_eye={:?} viewport={size:?} origin={origin:?} mesh_candidates={} hidden_terrain={hidden}",
        rays.len(),
        local_eye + origin,
        raw.len()
    );
    for (entity, handle, gt, name, terrain, patch, field, material) in raw {
        let Some(mesh) = assets.get(&handle) else {
            unsupported += usize::from(terrain);
            continue;
        };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            unsupported += usize::from(terrain);
            continue;
        }
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            unsupported += usize::from(terrain);
            continue;
        };
        let affine = gt.affine();
        let points = positions
            .iter()
            .map(|p| affine.transform_point3(Vec3::from_array(*p)).as_dvec3())
            .collect::<Vec<_>>();
        let lo = points
            .iter()
            .copied()
            .fold(DVec3::splat(f64::INFINITY), DVec3::min);
        let hi = points
            .iter()
            .copied()
            .fold(DVec3::splat(f64::NEG_INFINITY), DVec3::max);
        let ids = mesh.indices().map_or_else(
            || (0..points.len()).collect::<Vec<_>>(),
            |i| i.iter().collect(),
        );
        if ids.iter().any(|&i| i >= points.len()) {
            unsupported += usize::from(terrain);
            continue;
        }
        let uv = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(a)) if a.len() == points.len() => Some(a),
            _ => None,
        };
        let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(a)) if a.len() == points.len() => Some(a),
            _ => None,
        };
        let selected_hex = material
            .as_ref()
            .and_then(|h| materials?.get(h))
            .map(|m| m.extension.params.y);
        for (i, (_, from, ray)) in rays.iter().enumerate() {
            let end = *from + *ray * LIMIT;
            if (from.max(end).cmplt(lo)).any() || (from.min(end).cmpgt(hi)).any() {
                continue;
            }
            // One nearest actual triangle per submitted entity. Preserve
            // other nearby owners rather than masking an overlap.
            let mut best: Option<Hit> = None;
            for (triangle, tri) in ids.chunks_exact(3).enumerate() {
                let [a, b, c] = [points[tri[0]], points[tri[1]], points[tri[2]]];
                let Some((t, u, v)) = ray_triangle(*from, *ray, [a, b, c]) else {
                    continue;
                };
                if best.as_ref().is_some_and(|h| h.distance <= t) {
                    continue;
                }
                let radial = [a, b, c].map(|p| (p + origin).length());
                let border_m = colors.map(|x| {
                    let [p, q, r] = [tri[0], tri[1], tri[2]].map(|j| f64::from(x[j][3]));
                    p * (1. - u - v) + q * u + r * v
                });
                let pos = origin + *from + *ray * t;
                best = Some(Hit {
                    distance: t,
                    entity,
                    name: name.clone(),
                    terrain,
                    patch,
                    field,
                    selected_hex,
                    triangle,
                    packed_material: uv.map(|x| [tri[0], tri[1], tri[2]].map(|j| x[j][0])),
                    border_m,
                    radial_span_m: radial.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                        - radial.iter().copied().fold(f64::INFINITY, f64::min),
                    max_edge_m: a.distance(b).max(b.distance(c)).max(c.distance(a)),
                    normal_radial: (b - a)
                        .cross(c - a)
                        .normalize_or_zero()
                        .dot(pos.normalize_or_zero()),
                });
            }
            if let Some(hit) = best {
                hits[i].push(hit);
            }
        }
    }
    for ((pixel, from, ray), mut all) in rays.into_iter().zip(hits) {
        all.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        let best = all.iter().find(|h| h.terrain);
        let actual = surface_query::raycast(&physical, origin + from, ray, LIMIT);
        let physical_t = actual
            .as_ref()
            .ok()
            .and_then(|h| h.as_ref())
            .map(|h| h.distance_m);
        let detail = best.map(|h| {
            let body = origin + from + ray * h.distance;
            let sample = volume.sample(grid, body).ok();
            let pub_state = review_patch_publication(world, body);
            (
                h.distance,
                body,
                grid.hex_at(body),
                body.dot(plane),
                sample.map(|s| (body.length() - s.outer_radius_m, s.remaining_m, s.material)),
                pub_state,
                physical_t.map(|t| h.distance - t),
            )
        });
        let owners = all.iter().filter(|h| h.terrain).take(2).collect::<Vec<_>>();
        let other = all.iter().find(|h| !h.terrain);
        // Trace all classifications explicitly; None / errors never signify success.
        info!(
            "REVIEW E227 R6 scene={case} pixel={pixel:?} ray={ray:?} terrain={detail:?} physical={actual:?} owners={owners:?} nearest_other={other:?}"
        );
    }
    info!(
        "REVIEW E227 R6 scene={case} frame={frame} unsupported_terrain_candidates={unsupported}; submitted front faces, not proof of GPU occlusion/blend"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    const EYE: DVec3 = DVec3::new(406.5282912672072, 1735.1696633463912, 949.1879147402093);
    const TARGET: DVec3 = DVec3::new(404.2622435978041, 1722.3625720581076, 941.3366687683205);
    const A: DVec3 = DVec3::new(402.39000552662384, 1723.3990306578335, 939.6234793595262);
    const B: DVec3 = DVec3::new(405.9529280500445, 1720.5526031103816, 942.6271052646626);

    fn archived_sphere_crossing((x, y): (u32, u32), radius: f64) -> DVec3 {
        let forward = (TARGET - EYE).normalize();
        let right = forward.cross(EYE.normalize()).normalize();
        let up = right.cross(forward).normalize();
        let focal = 360. / (75_f64.to_radians() / 2.).tan();
        let ray = (forward
            + right * ((f64::from(x) + 0.5 - 640.) / focal)
            + up * ((360. - f64::from(y) - 0.5) / focal))
            .normalize();
        let projection = EYE.dot(ray);
        let discriminant = projection.powi(2) - EYE.length_squared() + radius.powi(2);
        EYE + ray * (-projection - discriminant.sqrt())
    }

    #[test]
    fn archived_teal_pixels_lie_in_selected_chart_band_not_interior_wedges() {
        // Archived screen-to-body projection, not the exact physical sample.
        let grid = PlanetGrid::new(2000., 10000.);
        assert_eq!(grid.len(), 4842);
        assert_eq!(grid.hex_at(A), HexId(899));
        assert_eq!(grid.hex_at(B), HexId(881));
        let mean_bed = (A.length() + B.length()) / 2.;
        let plane = chart_normal(&grid);
        for pixel in TEAL {
            let hit = archived_sphere_crossing(pixel, mean_bed);
            let d = hit.dot(plane);
            // Pixel-center and mean-bed approximation tolerance. The measured
            // central projected point is inside the 0.105m selected band.
            assert!(d.abs() <= 0.11, "{pixel:?}: {d}");
        }
        for pixel in WEDGE.into_iter().take(6) {
            for radius in [mean_bed, mean_bed + 8.8] {
                let d = archived_sphere_crossing(pixel, radius).dot(plane);
                assert!(d > 2., "{pixel:?}: {d}");
            }
        }
    }

    #[test]
    fn submitted_triangle_witness_rejects_backface_and_miss() {
        let tri = [
            DVec3::new(-1., -1., 0.),
            DVec3::new(1., -1., 0.),
            DVec3::new(0., 1., 0.),
        ];
        assert!((ray_triangle(DVec3::Z, -DVec3::Z, tri).unwrap().0 - 1.).abs() < 1e-12);
        assert!(ray_triangle(-DVec3::Z, DVec3::Z, tri).is_none());
        assert!(ray_triangle(DVec3::new(3., 0., 1.), -DVec3::Z, tri).is_none());
    }
}
