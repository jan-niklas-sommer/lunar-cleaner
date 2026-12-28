//! One shared array texture and one blended material for the entire pool.
//! bake.py prefilters each cel independently. There are no atlas seams at LOD.
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

pub(super) const CELLS: usize = 12;
const WIDTH: usize = 128;
const LEVELS: u32 = WIDTH.ilog2() + 1;
const LAYERS: usize = (super::IDS.len() + 1) * CELLS;
const SHADER: &str = "tool_vfx/paint.wesl";

#[derive(Asset, Debug, TypePath, AsBindGroup, Clone)]
pub(super) struct Paint {
    #[texture(0, dimension = "2d_array")]
    #[sampler(1)]
    pub(super) cells: Handle<Image>,
}

impl Material for Paint {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}

// Do the transfer conversion once per possible byte pair, never per draw.
// Straight sRGB in the editable PNG, premultiplied linear at GPU sampling.
fn premultiply() -> Vec<u8> {
    let mut table = vec![0; 256 * 256];
    for c in 0..256 {
        let v = c as f32 / 255.;
        let linear = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        for a in 0..256 {
            let x = linear * (a as f32 / 255.);
            let encoded = if x <= 0.0031308 {
                x * 12.92
            } else {
                1.055 * x.powf(1. / 2.4) - 0.055
            };
            table[a * 256 + c] = (encoded * 255.).round() as u8;
        }
    }
    table
}

pub(super) fn unpack(bytes: &[u8]) -> Result<Image, String> {
    let source = Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::MAIN_WORLD,
    )
    .map_err(|e| e.to_string())?;
    let stride = WIDTH * CELLS;
    if source.width() as usize != stride
        || source.height() as usize != WIDTH * (LAYERS / CELLS)
        || source.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb
    {
        return Err(
            "expected 12 columns of 128px RGBA8 sRGB cells for each tool and impact".into(),
        );
    }
    let pixels = source.data.ok_or("empty tool sheet")?;
    let table = premultiply();
    let mut gpu = Vec::with_capacity(WIDTH * WIDTH * 4 * LAYERS * 2 / 3 + 4 * LAYERS);
    for layer in 0..LAYERS {
        let mut row = layer / CELLS * WIDTH;
        for level in 0..LEVELS {
            let w = WIDTH >> level;
            for _ in 0..(w / 2).max(1) {
                let base = 4 * (row * stride + layer % CELLS * WIDTH);
                for rgba in pixels[base..base + 4 * w].chunks_exact(4) {
                    let offset = rgba[3] as usize * 256;
                    for &c in &rgba[..3] {
                        gpu.push(table[offset + c as usize]);
                    }
                    gpu.push(rgba[3]);
                }
                row += 1;
            }
        }
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: WIDTH as u32,
            height: WIDTH as u32 / 2,
            depth_or_array_layers: LAYERS as u32,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = LEVELS;
    image.sampler = ImageSampler::linear();
    image.data = Some(gpu);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_frames_are_separate_and_fully_mipped() {
        let image = unpack(include_bytes!("../../../assets/tool_vfx/frames.png")).unwrap();
        assert_eq!(image.texture_descriptor.mip_level_count, 8);
        let bytes = image.data.unwrap();
        let stride = 4 * (128 * 64 + 64 * 32 + 32 * 16 + 16 * 8 + 8 * 4 + 4 * 2 + 2 + 1);
        assert_eq!(bytes.len(), 180 * stride);
        for layer in bytes.chunks_exact(stride) {
            assert!(layer[stride - 1] > 0);
            for (i, p) in layer[..128 * 64 * 4].chunks_exact(4).enumerate() {
                if i % 128 == 0 || i % 128 == 127 || i / 128 == 0 || i / 128 == 63 {
                    assert_eq!(p, [0; 4]);
                }
            }
        }
        assert!(unpack(b"bad asset").is_err());
    }
}
