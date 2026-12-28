//! Presentation-only coverage for wide moving tools. Rebuild only resident
//! dirty chunks, always from the live frost scalar, including after reload.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::VertexAttributeValues,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
pub(crate) fn mask(
    mesh: &mut Mesh,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
    frost: &FrostSurface,
    grid: streaming::ChunkGrid,
    id: ChunkId,
    terrain: &ForestTerrain,
) -> Handle<StandardMaterial> {
    let dir = grid.center(id).unwrap();
    let origin = terrain.ground_position(dir).unwrap();
    let frame = LocalFrame::from_radial(origin, dir).unwrap();
    let Some(VertexAttributeValues::Float32x3(vertices)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!()
    };
    let offsets = vertices
        .iter()
        .map(|v| {
            let p = Vec3::from_array(*v).as_dvec3() + origin;
            let a = frame.body_to_local(p * (origin.length() / p.dot(dir)));
            bevy::math::DVec2::new(a.x, a.z)
        })
        .collect::<Vec<_>>();
    let lo = offsets.iter().copied().reduce(|a, b| a.min(b)).unwrap();
    let hi = offsets.iter().copied().reduce(|a, b| a.max(b)).unwrap();
    let extent = hi - lo;
    let uvs = offsets
        .iter()
        .map(|v| ((*v - lo) / extent).as_vec2().to_array())
        .collect::<Vec<_>>();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    const SIDE: u32 = 256;
    let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    let at = |q| (q as f64 + 0.5) / f64::from(SIDE);
    for y in 0..SIDE {
        let start = frame.local_to_body(DVec3::new(lo.x, 0., lo.y + at(y) * extent.y));
        let dx = frame.local_to_body(DVec3::X * extent.x) - origin;
        for x in 0..SIDE {
            let value = frost.frost_at(start + dx * at(x)).unwrap_or(255);
            pixels.extend_from_slice(&[255, 255, 255, value]);
        }
    }
    let tex = Image::new(
        Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    materials.add(StandardMaterial {
        base_color_texture: Some(images.add(tex)),
        alpha_mode: AlphaMode::Mask(0.5),
        perceptual_roughness: 0.88,
        reflectance: 0.18,
        ..default()
    })
}
