//! Shared linear brush array for the flat preview and streamed sphere.
//! Maps and channel order: assets/studio/ground/README.md.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub fn detail_array() -> Image {
    const SIDE: usize = 512;
    const LAYERS: usize = 10;
    const SOURCE: &[u8; SIDE * SIDE * 4 * LAYERS] =
        include_bytes!("../../assets/studio/ground/detail.bin");
    // Layer-major upload. All four channels are linear scalar fields.
    let mut bytes = Vec::with_capacity(SOURCE.len() * 4 / 3);
    for layer in SOURCE.chunks_exact(SIDE * SIDE * 4) {
        bytes.extend_from_slice(layer);
        let mut side = SIDE;
        while side > 1 {
            let start = bytes.len() - side * side * 4;
            for y in (0..side).step_by(2) {
                for x in (0..side).step_by(2) {
                    for c in 0..4 {
                        let i = start + (y * side + x) * 4 + c;
                        let j = i + side * 4;
                        let sum = bytes[i] as u16
                            + bytes[i + 4] as u16
                            + bytes[j] as u16
                            + bytes[j + 4] as u16;
                        bytes.push(((sum + 2) / 4) as u8);
                    }
                }
            }
            side /= 2;
        }
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: LAYERS as u32,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(bytes);
    image.texture_descriptor.mip_level_count = SIDE.ilog2() + 1;
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::Repeat;
    sampler.address_mode_v = ImageAddressMode::Repeat;
    sampler.anisotropy_clamp = 4;
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}
