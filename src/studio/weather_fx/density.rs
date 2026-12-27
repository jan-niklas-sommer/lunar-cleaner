//! E176 original bounded voxel density masks; presentation only.
use super::{WeatherGeometry, WeatherQuality, smooth};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
#[derive(Clone, Copy)]
pub(crate) struct VolumeProfile {
    pub center_y: f32,
    pub scale: Vec3,
    pub top: f32,
    pub bottom: f32,
    pub dims: UVec3,
}
impl VolumeProfile {
    pub fn new(geo: WeatherGeometry, q: WeatherQuality) -> Self {
        let bottom = geo.surface_y(geo.half_east_m, geo.half_south_m) - 0.55;
        let (top, dims) = match q {
            WeatherQuality::GroundLow => (5.8, UVec3::new(32, 20, 32)),
            WeatherQuality::VolumeHigh => (24., UVec3::new(48, 32, 48)),
        };
        Self {
            center_y: (top + bottom) * 0.5,
            scale: Vec3::new(geo.half_east_m * 2., top - bottom, geo.half_south_m * 2.),
            top,
            bottom,
            dims,
        }
    }
}
fn hash(mut h: u32) -> f32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    (h >> 8) as f32 / (1u32 << 24) as f32
}
fn lattice(p: IVec3) -> f32 {
    hash(
        (p.x as u32).wrapping_mul(0x9e3779b9)
            ^ (p.y as u32).wrapping_mul(0x85ebca6b)
            ^ (p.z as u32).wrapping_mul(0xc2b2ae35),
    )
}
fn noise(p: Vec3) -> f32 {
    let cell = p.floor().as_ivec3();
    let f = p - p.floor();
    let u = f * f * (Vec3::splat(3.) - 2. * f);
    let mut out = 0.;
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                let w = Vec3::new(
                    if x == 0 { 1. - u.x } else { u.x },
                    if y == 0 { 1. - u.y } else { u.y },
                    if z == 0 { 1. - u.z } else { u.z },
                );
                out += w.x * w.y * w.z * lattice(cell + IVec3::new(x, y, z));
            }
        }
    }
    out
}
pub(crate) fn density_bytes(g: WeatherGeometry, q: WeatherQuality) -> (VolumeProfile, Vec<u8>) {
    let spec = VolumeProfile::new(g, q);
    let d = spec.dims;
    let mut data = Vec::with_capacity((d.x * d.y * d.z) as usize);
    for z in 0..d.z {
        for y in 0..d.y {
            for x in 0..d.x {
                let u = Vec3::new(
                    x as f32 / (d.x - 1) as f32,
                    y as f32 / (d.y - 1) as f32,
                    z as f32 / (d.z - 1) as f32,
                );
                let xz = (Vec2::new(u.x, u.z) * 2. - Vec2::ONE)
                    * Vec2::new(g.half_east_m, g.half_south_m);
                let wy = spec.bottom + u.y * (spec.top - spec.bottom);
                let h = wy - g.surface_y(xz.x, xz.y);
                // All outer texels are genuinely zero; small x/z offsets don't expose
                // a hard FogVolume boundary. Ground layer tracks curvature.
                let edge = smooth(0.055, 0.21, u.x)
                    * smooth(0.055, 0.21, 1. - u.x)
                    * smooth(0.055, 0.21, u.z)
                    * smooth(0.055, 0.21, 1. - u.z)
                    * smooth(0., 0.07, u.y)
                    * smooth(0., 0.09, 1. - u.y);
                let base = smooth(-0.3, 0.20, h);
                let (falloff, detail) = match q {
                    WeatherQuality::GroundLow => {
                        let f = (-h.max(0.) / 2.0).exp() * (1. - smooth(3.2, 5.6, h));
                        (f, 0.65 + 0.35 * noise(u * Vec3::new(5., 1.7, 5.)))
                    }
                    WeatherQuality::VolumeHigh => {
                        // Turbulent visible drift over lower terrain and forest canopy.
                        let f =
                            0.45 * (-h.max(0.) / 5.0).exp() + 0.55 * (1. - smooth(10., 23.5, h));
                        (
                            f,
                            0.58 + 0.26 * noise(u * Vec3::new(5., 3., 5.))
                                + 0.16 * noise(u * Vec3::new(11., 6., 11.) + Vec3::splat(17.)),
                        )
                    }
                };
                data.push((255. * (edge * base * falloff * detail).clamp(0., 1.)).round() as u8);
            }
        }
    }
    (spec, data)
}
pub(crate) fn density_image(g: WeatherGeometry, q: WeatherQuality) -> Image {
    let (s, data) = density_bytes(g, q);
    let d = s.dims;
    let mut image = Image::new(
        Extent3d {
            width: d.x,
            height: d.y,
            depth_or_array_layers: d.z,
        },
        TextureDimension::D3,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_faded_volume_textures() {
        let g = WeatherGeometry::default();
        for q in [WeatherQuality::GroundLow, WeatherQuality::VolumeHigh] {
            let (s, a) = density_bytes(g, q);
            let d = s.dims;
            assert_eq!(a.len(), (d.x * d.y * d.z) as usize);
            assert!(a.iter().copied().max().unwrap() > 30);
            for z in 0..d.z {
                for y in 0..d.y {
                    for x in 0..d.x {
                        if x == 0
                            || x == d.x - 1
                            || y == 0
                            || y == d.y - 1
                            || z == 0
                            || z == d.z - 1
                        {
                            assert_eq!(a[(x + y * d.x + z * d.x * d.y) as usize], 0);
                        }
                    }
                }
            }
        }
        assert!(
            VolumeProfile::new(g, WeatherQuality::VolumeHigh).top
                > VolumeProfile::new(g, WeatherQuality::GroundLow).top * 3.
        );
    }
}
