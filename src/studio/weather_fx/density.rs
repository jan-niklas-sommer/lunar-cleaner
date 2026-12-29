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
/// Small bounded actual terrain-height lattice in the fixed horizontal fog
/// patch. The native caller samples only 25 real terrain points on movement,
/// not a full scene/terrain scan. Studio/default keeps the original texture.
pub(crate) const TERRAIN_SIDE:usize=5;
pub(crate) const TERRAIN_POINTS:usize=TERRAIN_SIDE*TERRAIN_SIDE;
pub(crate) fn terrain_profile(g:WeatherGeometry,heights:&[f32;TERRAIN_POINTS])->Option<VolumeProfile>{
    if !g.valid()||heights.iter().any(|h|!h.is_finite()||h.abs()>16.){return None;}
    let mut spec=VolumeProfile::new(g,WeatherQuality::VolumeHigh);
    let mut lo=f32::INFINITY;let mut hi=f32::NEG_INFINITY;
    for &h in heights{lo=lo.min(h);hi=hi.max(h);}
    spec.bottom=spec.bottom.min(lo-0.65);spec.top=spec.top.max(hi+24.);
    let height=spec.top-spec.bottom;
    // Fixed voxel/ray budget; refuse steep/unknown regions rather than an
    // inappropriately stretched sparse fog texture or enlarged world scan.
    if !(0.<height&&height<=40.){return None;}
    spec.center_y=(spec.top+spec.bottom)*0.5;spec.scale.y=height;Some(spec)
}
fn terrain_height(heights:&[f32;TERRAIN_POINTS],u:f32,v:f32)->f32{
    let x=u.clamp(0.,1.)*(TERRAIN_SIDE-1)as f32;let z=v.clamp(0.,1.)*(TERRAIN_SIDE-1)as f32;
    let ix=(x.floor()as usize).min(TERRAIN_SIDE-2);let iz=(z.floor()as usize).min(TERRAIN_SIDE-2);
    let fx=x-ix as f32;let fz=z-iz as f32;
    let a=heights[iz*TERRAIN_SIDE+ix];let b=heights[iz*TERRAIN_SIDE+ix+1];
    let c=heights[(iz+1)*TERRAIN_SIDE+ix];let d=heights[(iz+1)*TERRAIN_SIDE+ix+1];
    (a+(b-a)*fx)*(1.-fz)+(c+(d-c)*fx)*fz
}
/// The already existing original high density bytes are the sole noise/fog
/// basis. Resample only their vertical coordinate for each actual terrain
/// column (fixed 73728 output bytes) and mildly favor real local depressions.
/// No expensive noise rebuild, time step, new texture handle or fluid model.
pub(crate) fn resample_terrain(g:WeatherGeometry,heights:&[f32;TERRAIN_POINTS],original:&[u8])->Option<(VolumeProfile,Vec<u8>)>{
    let spec=terrain_profile(g,heights)?;let base=VolumeProfile::new(g,WeatherQuality::VolumeHigh);let d=base.dims;
    let len=(d.x*d.y*d.z)as usize;if original.len()!=len{return None;}
    let mut bytes=vec![0;len];let across=1./(TERRAIN_SIDE-1)as f32;
    for z in 0..d.z{for x in 0..d.x{
        let u=x as f32/(d.x-1)as f32;let v=z as f32/(d.z-1)as f32;
        let h=terrain_height(heights,u,v);
        let nearby=(terrain_height(heights,u-across,v)+terrain_height(heights,u+across,v)
            +terrain_height(heights,u,v-across)+terrain_height(heights,u,v+across))*0.25;
        let basin=smooth(0.20,2.4,(nearby-h).max(0.));
        let spherical=g.surface_y((2.*u-1.)*g.half_east_m,(2.*v-1.)*g.half_south_m);
        for y in 1..d.y-1{
            let t=y as f32/(d.y-1)as f32;
            let above=spec.bottom+t*(spec.top-spec.bottom)-h;
            // Shift the actual original stratified/noisy column to the true
            // terrain height, preserving all the original X/Z zero margins.
            let sy=(spherical+above-base.bottom)/(base.top-base.bottom)*(d.y-1)as f32;
            if !(0.<=sy&&sy<=(d.y-1)as f32){continue;}
            let iy=(sy.floor()as u32).min(d.y-2);let frac=sy-iy as f32;
            let a=f32::from(original[((z*d.y+iy)*d.x+x)as usize]);
            let b=f32::from(original[((z*d.y+iy+1)*d.x+x)as usize]);
            let gain=1.+0.32*basin*(1.-smooth(0.55,4.,above.max(0.)));
            let edge=smooth(0.,0.055,t)*smooth(0.,0.065,1.-t);
            let no_underground=smooth(-0.2,0.12,above);
            bytes[((z*d.y+y)*d.x+x)as usize]=((a+(b-a)*frac)*gain*edge*no_underground).round().clamp(0.,255.)as u8;
        }
    }}
    Some((spec,bytes))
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
