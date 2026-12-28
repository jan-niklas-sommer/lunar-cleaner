//! Visual-only normal detail for approved untextured tree models. The source
//! GLBs, palette, mesh positions, physical envelopes, and foliage stay intact.
use bevy::{
    asset::LoadState,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BarkKind {
    Pine,
    Birch,
}
impl BarkKind {
    fn texture(self) -> &'static str {
        match self {
            Self::Pine => "nature/models/textures/pinetree_bark_normal.ktx2",
            Self::Birch => "nature/models/textures/birchtree_bark_normal.ktx2",
        }
    }
    pub(super) fn for_path(path: &str) -> Option<Self> {
        let stem = path.strip_prefix("nature/models/")?.strip_suffix(".glb")?;
        let stem = stem
            .strip_suffix("_lod1")
            .or_else(|| stem.strip_suffix("_lod2"))
            .unwrap_or(stem);
        match stem {
            "pine_a" | "pine_b" | "pine_sapling" | "pine_sparse" | "creeping_mountain_pine" => {
                Some(Self::Pine)
            }
            "birch_a" | "birch_b" | "mountain_birch" => Some(Self::Birch),
            _ => None,
        }
    }
    pub(super) fn accepts(self, material: &str) -> bool {
        match self {
            Self::Pine => matches!(material, "bark" | "bark_light" | "bark_shadow"),
            Self::Birch => matches!(material, "birch_cream" | "birch_mark" | "birch_lichen"),
        }
    }
}

#[derive(Default)]
pub(super) struct DetailMaps {
    pine: Option<Handle<Image>>,
    birch: Option<Handle<Image>>,
}
pub(super) enum MapState {
    Ready(Handle<Image>),
    Waiting,
    Unavailable,
}
impl DetailMaps {
    pub(super) fn resolve(&mut self, server: &AssetServer, kind: BarkKind) -> MapState {
        let slot = match kind {
            BarkKind::Pine => &mut self.pine,
            BarkKind::Birch => &mut self.birch,
        };
        let handle = slot.get_or_insert_with(|| {
            server
                .load_builder()
                .with_settings(|s: &mut ImageLoaderSettings| {
                    s.is_srgb = false;
                    s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::Repeat,
                        address_mode_v: ImageAddressMode::Repeat,
                        ..ImageSamplerDescriptor::linear()
                    });
                })
                .load(kind.texture())
        });
        if server.is_loaded_with_dependencies(handle.id()) {
            return MapState::Ready(handle.clone());
        }
        if matches!(
            server.get_load_state(handle.id()),
            Some(LoadState::Failed(_))
        ) {
            return MapState::Unavailable;
        }
        MapState::Waiting
    }
}

const UV_PER_METRE: f32 = 1.8;

fn signed_area(uv: [Vec2; 3]) -> f32 {
    (uv[1] - uv[0]).perp_dot(uv[2] - uv[0])
}

/// Near the upright central stem use cylindrical UVs, unwrapped per triangle
/// so vertices on the +/- PI seam differ by whole texture periods. Horizontal
/// cap faces and outlying branches use a dominant-axis metre-space projection.
/// No face may have degenerate UVs (would invalidate the tangent basis).
fn triangle_uv(p: [Vec3; 3]) -> Option<[Vec2; 3]> {
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    if !n.is_finite() || n.length_squared() <= 1e-18 {
        return None;
    }
    let n = n.normalize();
    let radial = |v: Vec3| Vec2::new(v.x, v.z).length();
    if n.y.abs() < 0.72 && p.iter().all(|v| radial(*v) > 0.005 && radial(*v) <= 0.38) {
        // Negative sign gives increasing U a consistent outward tangent basis.
        let mut u = p.map(|v| -v.z.atan2(v.x) / std::f32::consts::TAU);
        let anchor = u[0];
        for val in &mut u[1..] {
            *val -= (*val - anchor).round();
        }
        let uv = std::array::from_fn(|i| Vec2::new(u[i], p[i].y * UV_PER_METRE));
        if signed_area(uv).abs() > 1e-9 {
            return Some(uv);
        }
    }
    // Projection onto the plane perpendicular to the dominant face normal;
    // sign keeps the texture basis consistent with the face winding.
    let a = n.abs();
    let uv = if a.x >= a.y && a.x >= a.z {
        p.map(|v| Vec2::new(-v.z * n.x.signum(), v.y))
    } else if a.y >= a.z {
        p.map(|v| Vec2::new(v.x, -v.z * n.y.signum()))
    } else {
        p.map(|v| Vec2::new(v.x * n.z.signum(), v.y))
    }
    .map(|v| v * UV_PER_METRE);
    (uv.iter().all(|v| v.is_finite()) && signed_area(uv).abs() > 1e-9).then_some(uv)
}

/// Make a private renderer clone once per cached woody primitive. Face-local
/// UV seam duplication does not change vertex positions, normals or shape;
/// default source mesh/material remains the safe fallback if data is absent.
pub(super) fn detailed_mesh(source: &Mesh) -> Option<Mesh> {
    if source.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let mut mesh = source.clone();
    mesh.try_duplicate_vertices().ok()?;
    let VertexAttributeValues::Float32x3(positions) =
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
    else {
        return None;
    };
    let VertexAttributeValues::Float32x3(normals) =
        mesh.try_attribute(Mesh::ATTRIBUTE_NORMAL).ok()?
    else {
        return None;
    };
    if positions.len() != normals.len() || positions.is_empty() || positions.len() % 3 != 0 {
        return None;
    }
    let mut uv = Vec::with_capacity(positions.len());
    for tri in positions.chunks_exact(3) {
        let p = std::array::from_fn(|i| Vec3::from_array(tri[i]));
        uv.extend(triangle_uv(p)?.map(|v| v.to_array()));
    }
    mesh.try_insert_attribute(Mesh::ATTRIBUTE_UV_0, uv).ok()?;
    mesh.generate_tangents().ok()?;
    let VertexAttributeValues::Float32x4(tangents) =
        mesh.try_attribute(Mesh::ATTRIBUTE_TANGENT).ok()?
    else {
        return None;
    };
    if tangents.iter().any(|t| t.iter().any(|x| !x.is_finite())) {
        return None;
    }
    Some(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detail_is_bark_only_and_lod_stable() {
        for path in [
            "nature/models/pine_a.glb",
            "nature/models/pine_a_lod1.glb",
            "nature/models/pine_a_lod2.glb",
        ] {
            let kind = BarkKind::for_path(path).unwrap();
            assert_eq!(kind, BarkKind::Pine);
            assert!(kind.accepts("bark_light"));
            assert!(!kind.accepts("needle_tip"));
        }
        assert_eq!(
            BarkKind::for_path("nature/models/birch_b_lod2.glb"),
            Some(BarkKind::Birch)
        );
        assert!(BarkKind::Birch.accepts("birch_lichen"));
        assert!(!BarkKind::Birch.accepts("birch_leaf"));
        assert_eq!(BarkKind::for_path("nature/models/stone_a.glb"), None);
    }
    #[test]
    fn bark_projection_unwraps_cylinder_seams_and_caps() {
        let seam = [
            Vec3::new(-0.15, 0.0, -0.02),
            Vec3::new(-0.15, 0.0, 0.02),
            Vec3::new(-0.15, 0.6, -0.02),
        ];
        let uv = triangle_uv(seam).unwrap();
        assert!((uv[0].x - uv[1].x).abs() < 0.1);
        assert!(signed_area(uv).abs() > 1.0e-5);
        let cap = [Vec3::ZERO, Vec3::X * 0.15, Vec3::Z * 0.15];
        assert!(signed_area(triangle_uv(cap).unwrap()).abs() > 0.01);
        assert!(triangle_uv([Vec3::ZERO; 3]).is_none());
    }
}
