//! Stonework for the fixed terrain previews. Dimensions are already baked
//! into the mesh. Use unit transform scale, and pass the center in the same
//! building-local frame for every step so re-centering cannot change the UVs.
use bevy::prelude::*;

// Authored projection spacing from art/claude-cozy/texturen/auflegen.py.
const STONE_PERIOD_M: f32 = 1.5;

// Match StoneDark and the 1.5 m box projection in Claude's texturen/auflegen.py.
// Bake UVs before tangent generation. Preserve the existing dimensions, vertex
// positions, indices, and collision anchors, even on narrow approach steps.
pub fn step_mesh(size: Vec3, origin: Vec3) -> Mesh {
    use bevy::mesh::VertexAttributeValues::Float32x3;
    let mut mesh = Mesh::from(Cuboid::from_size(size));
    let (Some(Float32x3(points)), Some(Float32x3(normals))) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
    ) else {
        unreachable!("Bevy Cuboid positions and face normals")
    };
    let uv: Vec<[f32; 2]> = points
        .iter()
        .zip(normals)
        .map(|(&vertex, normal)| {
            let p = (Vec3::from_array(vertex) + origin) / STONE_PERIOD_M;
            if normal[1].abs() > 0.5 {
                [p.x, p.z * normal[1]]
            } else if normal[0].abs() > 0.5 {
                [-p.z * normal[0], -p.y]
            } else {
                [p.x * normal[2], -p.y]
            }
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.generate_tangents()
        .expect("nondegenerate masonry faces");
    mesh
}

pub fn stone(assets: &AssetServer) -> StandardMaterial {
    use bevy::image::{
        ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
    };
    let map = |name: &'static str, color: bool| -> Handle<Image> {
        assets
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = color;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(name)
    };
    let orm = map("forest/claude/texturen/stein_orm.png", false);
    StandardMaterial {
        base_color: Color::linear_rgb(0.17216, 0.15943, 0.20685),
        base_color_texture: Some(map("forest/claude/texturen/stein_basecolor.png", true)),
        normal_map_texture: Some(map("forest/claude/texturen/stein_normal.png", false)),
        occlusion_texture: Some(orm.clone()),
        metallic_roughness_texture: Some(orm),
        perceptual_roughness: 1.,
        metallic: 0.,
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3, Float32x4};

    #[test]
    fn step_preserves_support_and_texture_scale_on_all_six_faces() {
        let size = Vec3::new(2.76, 0.18, 0.43);
        let mesh = step_mesh(size, Vec3::new(0.61, -0.07, -4.95));
        let Some(Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let Some(Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else {
            panic!()
        };
        let Some(Float32x4(tangents)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT) else {
            panic!()
        };
        let Some(Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!()
        };
        let indices = mesh.indices().unwrap().iter().collect::<Vec<_>>();
        assert_eq!(indices.len(), 36);
        for triangle in indices.chunks_exact(3) {
            for i in 0..3 {
                let a = triangle[i];
                let b = triangle[(i + 1) % 3];
                let p = Vec3::from(points[a]);
                let normal = Vec3::from(normals[a]);
                let tangent = Vec4::from(tangents[a]);
                assert_eq!(p.abs(), size * 0.5);
                assert!(tangent.is_finite() && tangent.truncate().is_normalized());
                assert_eq!(tangent.w.abs(), 1.);
                assert!(normal.dot(tangent.truncate()).abs() < 1e-5);
                let metres = p.distance(Vec3::from(points[b]));
                let period = Vec2::from(uv[a]).distance(Vec2::from(uv[b]));
                assert!((metres - STONE_PERIOD_M * period).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn adjacent_treads_keep_the_same_projected_pattern_at_the_riser() {
        fn edge(origin: Vec3, sign: f32) -> Vec<Vec2> {
            let mesh = step_mesh(Vec3::new(1.12, 0.18, 0.43), origin);
            let Some(Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!()
            };
            let Some(Float32x3(n)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else {
                panic!()
            };
            let Some(Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
                panic!()
            };
            let mut result = (0..p.len())
                .filter(|&i| n[i][1] > 0. && p[i][2] * sign > 0.)
                .map(|i| Vec2::from(uv[i]))
                .collect::<Vec<_>>();
            result.sort_by(|a, b| a.x.total_cmp(&b.x));
            result
        }
        let base = Vec3::new(0.3, 0.28, -3.2);
        let a = edge(base, -1.);
        let b = edge(base - Vec3::new(0., 0.18, 0.43), 1.);
        assert_eq!((a.len(), b.len()), (2, 2));
        for (u, v) in a.into_iter().zip(b) {
            assert!(u.distance(v) < 1e-6);
        }
    }
}
