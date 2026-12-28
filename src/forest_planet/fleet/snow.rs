//! Presentation-only coverage for wide moving tools. Rebuild only resident
//! dirty chunks, always from the live frost scalar, including after reload.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::VertexAttributeValues,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
/// Render address index, bounded by the streaming grid (6 * side²) even
/// for a fully thawed planet. No coverage/area values live in this index.
/// A tile can straddle chunk boundaries. Test all four corners, nudged
/// outward by one canonical scalar cell to cover seams on adjoining faces.
pub(crate) fn remember(
    chunks: &mut BTreeSet<ChunkId>,
    frost: &FrostSurface,
    grid: streaming::ChunkGrid,
    tiles: &[thaw::FrostTileSnapshot],
) -> Result<(), String> {
    let scale = 2. / f64::from(frost.face_resolution());
    let edge = f64::from(frost.tile_edge());
    for tile in tiles {
        let k = tile.key;
        let x = f64::from(k.x) * edge;
        let y = f64::from(k.y) * edge;
        for u in [x - 1., x + edge + 1.] {
            for v in [y - 1., y + edge + 1.] {
                let q = k.face.direction(u * scale - 1., v * scale - 1.);
                chunks.insert(grid.cell_for(q).ok_or("Ungültige Adresse der Schneespur")?);
            }
        }
    }
    Ok(())
}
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
