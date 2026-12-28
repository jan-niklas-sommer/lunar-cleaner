//! CPU visibility check for actual animated woodland snow contacts.
//! Mirrors only local_frost.wesl's opaque geometry coverage discard:
//! VERTEX_COLORS && interpolated alpha <= 0.0001. Ordinary solid/ice meshes
//! must use Opaque, not interpret an unrelated color attribute as coverage.

use bevy::{
    math::{Affine3A, Vec3},
    mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues},
    picking::mesh_picking::ray_cast::{Backfaces, RayMeshHit, ray_mesh_intersection},
    shape::Ray3d,
};

pub const SNOW_DISCARD_ALPHA: f32 = 0.0001;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnowCoverageMode {
    /// Ordinary opaque mesh, authored snow without coverage vertex colors, or
    /// icicle/cap whose renderer does not use this shader coverage channel.
    Opaque,
    /// The animated LocalSnowMesh whose actual shader reads vertex color alpha.
    ShaderVertexAlpha,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoverageError {
    MissingColor,
    MalformedColor,
    MalformedTriangle,
    InvalidBarycentric,
    InvalidIntersection,
    WorkLimit,
}

struct CoverageView<'a> {
    positions: &'a [[f32; 3]],
    colors: &'a [[f32; 4]],
    indices: Option<&'a Indices>,
}

impl<'a> CoverageView<'a> {
    fn new(mesh: &'a Mesh) -> Result<Self, CoverageError> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return Err(CoverageError::MalformedTriangle);
        }
        let Ok(VertexAttributeValues::Float32x3(positions)) =
            mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err(CoverageError::MalformedTriangle);
        };
        let colors = match mesh.try_attribute_option(Mesh::ATTRIBUTE_COLOR) {
            Ok(Some(VertexAttributeValues::Float32x4(colors))) => colors,
            Ok(None) => return Err(CoverageError::MissingColor),
            _ => return Err(CoverageError::MalformedColor),
        };
        if colors.len() != positions.len() {
            return Err(CoverageError::MalformedColor);
        }
        let indices = mesh
            .try_indices_option()
            .map_err(|_| CoverageError::MalformedTriangle)?;
        let result = Self {
            positions,
            colors,
            indices,
        };
        if !result.index_count().is_multiple_of(3) {
            return Err(CoverageError::MalformedTriangle);
        }
        Ok(result)
    }

    fn index_count(&self) -> usize {
        match self.indices {
            Some(Indices::U16(i)) => i.len(),
            Some(Indices::U32(i)) => i.len(),
            None => self.positions.len(),
        }
    }
    fn triangle_count(&self) -> usize {
        self.index_count() / 3
    }

    fn triangle_indices(&self, triangle: usize) -> Result<[usize; 3], CoverageError> {
        if triangle >= self.triangle_count() {
            return Err(CoverageError::MalformedTriangle);
        }
        let i = triangle * 3;
        let ids = match self.indices {
            Some(Indices::U16(v)) => [v[i] as usize, v[i + 1] as usize, v[i + 2] as usize],
            Some(Indices::U32(v)) => [v[i] as usize, v[i + 1] as usize, v[i + 2] as usize],
            None => [i, i + 1, i + 2],
        };
        if ids.iter().any(|&v| v >= self.positions.len()) {
            return Err(CoverageError::MalformedTriangle);
        }
        Ok(ids)
    }

    fn alpha(&self, ids: [usize; 3]) -> Result<[f32; 3], CoverageError> {
        let alpha = ids.map(|i| self.colors[i][3]);
        if alpha
            .iter()
            .any(|&a| !a.is_finite() || !(0. ..=1.).contains(&a))
        {
            return Err(CoverageError::MalformedColor);
        }
        Ok(alpha)
    }

    fn visible(&self, hit: &RayMeshHit) -> Result<bool, CoverageError> {
        let triangle = hit.triangle_index.ok_or(CoverageError::MalformedTriangle)?;
        let alpha = self.alpha(self.triangle_indices(triangle)?)?;
        coverage_alpha_visible(alpha, hit.barycentric_coords)
    }
}

fn coverage_alpha_visible(alpha: [f32; 3], barycentric: Vec3) -> Result<bool, CoverageError> {
    // Bevy reports (w,u,v) in original triangle index order; use actual
    // interpolation, not nearest vertex or average coverage.
    if !barycentric.is_finite()
        || barycentric.min_element() < -1e-6
        || barycentric.max_element() > 1. + 1e-6
        || (barycentric.element_sum() - 1.).abs() > 1e-5
    {
        return Err(CoverageError::InvalidBarycentric);
    }
    // Constant coverage remains mathematically constant at the boundary.
    // Avoid a sum-of-weights rounding artifact turning an exactly collapsed
    // triangle into a visible one.
    if alpha.iter().all(|&a| a <= SNOW_DISCARD_ALPHA) {
        return Ok(false);
    }
    if alpha.iter().all(|&a| a > SNOW_DISCARD_ALPHA) {
        return Ok(true);
    }
    let amount = Vec3::from_array(alpha).dot(barycentric);
    if !amount.is_finite() {
        return Err(CoverageError::MalformedColor);
    }
    Ok(amount > SNOW_DISCARD_ALPHA)
}

/// Evaluate coverage at an actual Bevy mesh hit. A shader-tagged animated
/// mesh without the required Float32x4 attribute is malformed: callers must
/// suppress thaw instead of converting the missing information into a hit.
pub fn coverage_visible(
    mesh: &Mesh,
    hit: &RayMeshHit,
    mode: SnowCoverageMode,
) -> Result<bool, CoverageError> {
    match mode {
        SnowCoverageMode::Opaque => Ok(true),
        SnowCoverageMode::ShaderVertexAlpha => CoverageView::new(mesh)?.visible(hit),
    }
}

/// Keep Bevy's nearest triangle if visible. When the geometric nearest point
/// is discarded by the snow shader, it must neither occlude nor be returned
/// as thawable. Search the remaining triangles of the same mesh so a later
/// visible snow surface is still considered. The caller shares its existing
/// per-frame mesh work budget and still enforces the configured local reach
/// on the returned actual hit.
pub fn nearest_visible_after_hit(
    mesh: &Mesh,
    transform: &Affine3A,
    ray: Ray3d,
    first: RayMeshHit,
    mode: SnowCoverageMode,
    triangle_budget: &mut usize,
) -> Result<Option<RayMeshHit>, CoverageError> {
    if mode == SnowCoverageMode::Opaque {
        return Ok(Some(first));
    }
    let view = CoverageView::new(mesh)?;
    if view.visible(&first)? {
        return Ok(Some(first));
    }
    // The initial whole-mesh query already found first; each additional
    // triangle inspected now consumes the same bounded contact budget.
    *triangle_budget = triangle_budget
        .checked_sub(view.triangle_count())
        .ok_or(CoverageError::WorkLimit)?;
    if !first.distance.is_finite() || first.distance < 0. {
        return Err(CoverageError::InvalidIntersection);
    }
    let mut best: Option<RayMeshHit> = None;
    for triangle in 0..view.triangle_count() {
        let ids = view.triangle_indices(triangle)?;
        let alpha = view.alpha(ids)?;
        if alpha.iter().all(|&a| a <= SNOW_DISCARD_ALPHA) {
            continue;
        }
        let positions = ids.map(|i| view.positions[i]);
        if positions.iter().any(|&p| !Vec3::from_array(p).is_finite()) {
            return Err(CoverageError::MalformedTriangle);
        }
        let Some(mut hit) = ray_mesh_intersection::<u32>(
            ray,
            transform,
            &positions,
            None,
            None,
            None,
            Backfaces::Include,
        ) else {
            continue;
        };
        if !hit.distance.is_finite() || hit.distance < 0. {
            return Err(CoverageError::InvalidIntersection);
        }
        if !coverage_alpha_visible(alpha, hit.barycentric_coords)? {
            continue;
        }
        hit.triangle_index = Some(triangle);
        let replace = best.as_ref().is_none_or(|old| {
            hit.distance < old.distance
                || (hit.distance == old.distance && hit.triangle_index < old.triangle_index)
        });
        if replace {
            best = Some(hit);
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, math::Dir3};

    fn mesh(positions: Vec<[f32; 3]>, alpha: Option<Vec<f32>>, indices: Option<Indices>) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        if let Some(alpha) = alpha {
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                alpha
                    .into_iter()
                    .map(|a| [1., 1., 1., a])
                    .collect::<Vec<_>>(),
            );
        }
        if let Some(indices) = indices {
            mesh.insert_indices(indices);
        }
        mesh
    }
    fn triangle(z: f32) -> [[f32; 3]; 3] {
        [[0., 0., z], [1., 0., z], [0., 1., z]]
    }
    fn hit(mesh: &Mesh, xy: Vec3) -> RayMeshHit {
        let ray = Ray3d::new(xy, Dir3::Z);
        let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!()
        };
        match mesh.indices() {
            Some(Indices::U16(i)) => ray_mesh_intersection(
                ray,
                &Affine3A::IDENTITY,
                p,
                None,
                Some(i),
                None,
                Backfaces::Include,
            )
            .unwrap(),
            Some(Indices::U32(i)) => ray_mesh_intersection(
                ray,
                &Affine3A::IDENTITY,
                p,
                None,
                Some(i),
                None,
                Backfaces::Include,
            )
            .unwrap(),
            None => ray_mesh_intersection::<u32>(
                ray,
                &Affine3A::IDENTITY,
                p,
                None,
                None,
                None,
                Backfaces::Include,
            )
            .unwrap(),
        }
    }

    #[test]
    fn exact_shader_threshold_and_opaque_no_color() {
        let p = triangle(0.2).to_vec();
        let origin = Vec3::new(0.2, 0.2, 0.);
        for (a, expected) in [
            (0., false),
            (SNOW_DISCARD_ALPHA, false),
            (f32::from_bits(SNOW_DISCARD_ALPHA.to_bits() + 1), true),
            (0.5, true),
            (1., true),
        ] {
            let m = mesh(p.clone(), Some(vec![a; 3]), None);
            assert_eq!(
                coverage_visible(&m, &hit(&m, origin), SnowCoverageMode::ShaderVertexAlpha),
                Ok(expected)
            );
        }
        let m = mesh(p, None, None);
        let h = hit(&m, origin);
        assert_eq!(coverage_visible(&m, &h, SnowCoverageMode::Opaque), Ok(true));
        assert_eq!(
            coverage_visible(&m, &h, SnowCoverageMode::ShaderVertexAlpha),
            Err(CoverageError::MissingColor)
        );
        let m = mesh(triangle(0.2).to_vec(), Some(vec![0.; 3]), None);
        assert_eq!(
            coverage_visible(&m, &hit(&m, origin), SnowCoverageMode::Opaque),
            Ok(true)
        );
    }

    #[test]
    fn actual_barycentric_hit_not_triangle_average_indexed_or_unindexed() {
        let p = triangle(0.2).to_vec();
        let mode = SnowCoverageMode::ShaderVertexAlpha;
        for indices in [
            None,
            Some(Indices::U16(vec![2, 0, 1])),
            Some(Indices::U32(vec![1, 2, 0])),
        ] {
            let m = mesh(p.clone(), Some(vec![0., 0., 1.]), indices);
            let close = hit(&m, Vec3::new(0.2, 0.00005, 0.));
            let visible = hit(&m, Vec3::new(0.2, 0.25, 0.));
            assert_eq!(coverage_visible(&m, &close, mode), Ok(false));
            assert_eq!(coverage_visible(&m, &visible, mode), Ok(true));
        }
        let m = mesh(p, Some(vec![0., 0., 1.]), None);
        assert_eq!(
            coverage_visible(&m, &hit(&m, Vec3::new(0.2, SNOW_DISCARD_ALPHA, 0.)), mode),
            Ok(false)
        );
    }

    #[test]
    fn hidden_first_triangle_does_not_occlude_same_mesh_visible_triangle() {
        let p = triangle(0.2).into_iter().chain(triangle(0.4)).collect();
        let m = mesh(
            p,
            Some(vec![0., 0., 0., 1., 1., 1.]),
            Some(Indices::U32((0..6).collect())),
        );
        let origin = Vec3::new(0.2, 0.2, 0.);
        let first = hit(&m, origin);
        assert_eq!(first.triangle_index, Some(0));
        let mut budget = 2;
        let next = nearest_visible_after_hit(
            &m,
            &Affine3A::IDENTITY,
            Ray3d::new(origin, Dir3::Z),
            first,
            SnowCoverageMode::ShaderVertexAlpha,
            &mut budget,
        )
        .unwrap()
        .unwrap();
        assert_eq!(next.triangle_index, Some(1));
        assert!((next.distance - 0.4).abs() < 1e-6);
        assert_eq!(budget, 0);
    }

    #[test]
    fn all_collapsed_is_no_contact_and_malformed_required_coverage_fails_closed() {
        let origin = Vec3::new(0.2, 0.2, 0.);
        let ray = Ray3d::new(origin, Dir3::Z);
        let m = mesh(triangle(0.2).to_vec(), Some(vec![0.; 3]), None);
        assert!(
            nearest_visible_after_hit(
                &m,
                &Affine3A::IDENTITY,
                ray,
                hit(&m, origin),
                SnowCoverageMode::ShaderVertexAlpha,
                &mut 1
            )
            .unwrap()
            .is_none()
        );
        assert!(matches!(
            nearest_visible_after_hit(
                &m,
                &Affine3A::IDENTITY,
                ray,
                hit(&m, origin),
                SnowCoverageMode::ShaderVertexAlpha,
                &mut 0
            ),
            Err(CoverageError::WorkLimit)
        ));
        for alpha in [vec![0., 0.], vec![0., f32::NAN, 1.], vec![0., -0.1, 1.]] {
            let m = mesh(triangle(0.2).to_vec(), Some(alpha), None);
            assert_eq!(
                coverage_visible(&m, &hit(&m, origin), SnowCoverageMode::ShaderVertexAlpha),
                Err(CoverageError::MalformedColor)
            );
        }
        let mut m = mesh(triangle(0.2).to_vec(), Some(vec![1.; 3]), None);
        *m.attribute_mut(Mesh::ATTRIBUTE_COLOR).unwrap() =
            VertexAttributeValues::Float32x3(vec![[1., 1., 1.]; 3]);
        assert_eq!(
            coverage_visible(&m, &hit(&m, origin), SnowCoverageMode::ShaderVertexAlpha),
            Err(CoverageError::MalformedColor)
        );
    }
}
