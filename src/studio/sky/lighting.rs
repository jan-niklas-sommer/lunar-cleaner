//! Cheap directional indirect environment from the approved E235 painted
//! sky's *low-frequency* linear gradient, not another renderer/sky capture.
//! No invented sun, terrain bounce, cloud texture or aurora reflection.
use super::PaintedLightRead;
use bevy::{asset::RenderAssetUsages,image::{ImageSampler,ImageSamplerDescriptor},prelude::*,
    render::render_resource::{Extent3d,TextureDataOrder,TextureDimension,TextureFormat,TextureViewDescriptor,TextureViewDimension}};

pub(crate) const DIFFUSE_SIDE:u32=8;
pub(crate) const SPECULAR_SIDE:u32=16;
pub(crate) const SPECULAR_MIPS:u32=5;
const SAMPLES:usize=48;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct OpticalKey {elevation:i16,cover:u8,night:u8,intensity:u8}
impl OpticalKey {
    pub(crate) fn from_read(r:PaintedLightRead)->Option<Self>{
        r.input.frame().ok()?;r.art.validate().ok()?;
        if r.art.orbit!=0.||r.input.intensity<=0.{return None;}
        Some(Self{elevation:(r.input.sun_elevation_deg*2.).round() as i16,
            cover:(r.art.cloud_cover*64.).round() as u8,night:(r.art.night*64.).round() as u8,
            intensity:(r.input.intensity*32.).round() as u8})
    }
    /// A throttled previous optical field is allowed only for a tiny current
    /// drift (max one degree, 3.125% weather/night and 6.25% intensity).
    pub(crate) fn near(self,b:Self)->bool{
        self.elevation.abs_diff(b.elevation)<=2&&self.cover.abs_diff(b.cover)<=2
            &&self.night.abs_diff(b.night)<=2&&self.intensity.abs_diff(b.intensity)<=2
    }
}
fn smooth(lo:f32,hi:f32,v:f32)->f32{let t=((v-lo)/(hi-lo)).clamp(0.,1.);t*t*(3.-2.*t)}
/// Direct port of the base/haze linear palette in the approved original
/// `assets/studio/skybox-probe/painted.wesl` (horizon/middle/zen, warm, over,
/// night). Broad radiance only: no sunny disk/high-frequency artwork is
/// baked into an already separately illuminated scene. The +X tangent points
/// toward the current sun; +Y is the actual radial up, not camera up.
fn base_radiance(r:PaintedLightRead,d:Vec3)->Vec3 {
    let h=d.y.max(0.);let night=r.art.night;
    let bearing=smooth(0.,0.015,r.input.sun_elevation_deg.to_radians().cos().abs());
    let facing=(0.5+0.5*d.x/(d.x*d.x+d.z*d.z).sqrt().max(1e-5)*bearing).clamp(0.,1.);
    let warm=(1.-smooth(6.,28.,r.input.sun_elevation_deg))*(1.-night);
    let over=smooth(0.06,1.,r.art.cloud_cover);
    let horizon=Vec3::new(0.35,1.18,2.60).lerp(Vec3::new(2.95,0.64,0.19),warm*(0.62+0.38*facing))
        .lerp(Vec3::new(0.85,1.11,1.23),over).lerp(Vec3::new(0.036,0.090,0.15),night);
    let middle=Vec3::new(0.012,0.58,2.55).lerp(Vec3::new(0.61,0.20,0.53),warm)
        .lerp(Vec3::new(0.33,0.61,0.79),over).lerp(Vec3::new(0.010,0.041,0.105),night);
    let zen=Vec3::new(0.008,0.26,1.59).lerp(Vec3::new(0.09,0.095,0.48),warm)
        .lerp(Vec3::new(0.16,0.33,0.51),over).lerp(Vec3::new(0.003,0.009,0.037),night);
    let rgb=horizon.lerp(middle,1.-(-h*4.9).exp()).lerp(zen,smooth(0.12,0.94,h))
        .lerp(Vec3::new(1.32,1.65,1.72),0.27*(-d.y.abs()*10.).exp()*(1.-warm)*(1.-night)*(1.-over));
    // Unknown ground reflection is zero, with a gently tapered horizon band.
    // The existing retained ambient share still serves opaque local geometry.
    rgb*r.input.intensity*smooth(-0.15,0.,d.y)
}
/// WebGPU cubemap (+X,-X,+Y,-Y,+Z,-Z), pixel centre direction. Bevy samples
/// left-handed Z after rotating the world ray; the broad palette is symmetric
/// in this axis, so no artificial azimuthal rotation or second sky frame.
fn direction(face:u32,x:u32,y:u32,side:u32)->Vec3 {
    let u=2.*(x as f32+0.5)/side as f32-1.;let v=2.*(y as f32+0.5)/side as f32-1.;
    match face{0=>Vec3::new(1.,-v,-u),1=>Vec3::new(-1.,-v,u),2=>Vec3::new(u,1.,v),
        3=>Vec3::new(u,-1.,-v),4=>Vec3::new(u,-v,1.),_=>Vec3::new(-u,-v,-1.)}.normalize()
}
fn samples(read:PaintedLightRead)->[(Vec3,Vec3);SAMPLES]{
    std::array::from_fn(|i|{
        let y=1.-2.*(i as f32+0.5)/SAMPLES as f32;
        let rad=(1.-y*y).max(0.).sqrt();let(s,c)=(i as f32*2.39996323).sin_cos();
        let d=Vec3::new(rad*c,y,rad*s);(d,base_radiance(read,d))
    })
}
fn convolve(samples:&[(Vec3,Vec3);SAMPLES],dir:Vec3,power:u32)->Vec3{
    let mut total=Vec3::ZERO;let mut norm=0.;
    for (toward,value) in samples {
        let dot=dir.dot(*toward).max(0.);
        let w=match power{0=>1.,1=>dot,2=>dot*dot,4=>dot.powi(4),_=>dot.powi(8)};
        total+=*value*w;norm+=w;
    }
    total/norm.max(1e-6)
}
fn encode(values:Vec<Vec3>,peak:f32)->Option<Vec<u8>>{
    let mut result=Vec::with_capacity(values.len()*4);
    for v in values{let c=v/peak;
        if !c.is_finite()||c.min_element()<0.||c.max_element()>1.00001{return None;}
        result.extend(c.to_array().map(|x|(255.*x.clamp(0.,1.)).round() as u8));result.push(255);
    }
    Some(result)
}
fn image(side:u32,mips:u32,data:Vec<u8>)->Image {
    // Image::new checks the base-level byte size; append the full explicitly
    // layer-major prefiltered chain afterwards. One shared linear cube each.
    let mut out=Image::new(Extent3d{width:side,height:side,depth_or_array_layers:6},TextureDimension::D2,
        vec![0;(side*side*6*4)as usize],TextureFormat::Rgba8Unorm,RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD);
    out.data=Some(data);out.data_order=TextureDataOrder::LayerMajor;
    out.texture_descriptor.mip_level_count=mips;
    out.texture_view_descriptor=Some(TextureViewDescriptor{dimension:Some(TextureViewDimension::Cube),..default()});
    out.sampler=ImageSampler::Descriptor(ImageSamplerDescriptor::linear());out
}
/// One tiny diffuse cosine convolution and broad specular lobe mip chain.
/// Strictly not a high-resolution captured/physical GGX mirror: the approved
/// gradient is enough for coherent coloured environment light at modest cost.
/// 48 fixed directional taps, ~9.5 KiB total RGBA8 GPU data, no texture atlas
/// reads or expensive world render. Normalize once across the shared cubes;
/// the native rig budgets the actual absolute intensity independently.
pub(crate) fn build(read:PaintedLightRead)->Option<(Image,Image)>{
    OpticalKey::from_read(read)?;
    let sample=samples(read);
    let mut diffuse=Vec::with_capacity((6*DIFFUSE_SIDE*DIFFUSE_SIDE)as usize);
    let mut specular=Vec::with_capacity((6*(256+64+16+4+1))as usize);
    let mut peak=0.0f32;
    for face in 0..6{for y in 0..DIFFUSE_SIDE{for x in 0..DIFFUSE_SIDE{
        let c=convolve(&sample,direction(face,x,y,DIFFUSE_SIDE),1);peak=peak.max(c.max_element());diffuse.push(c);
    }}}
    for face in 0..6{for mip in 0..SPECULAR_MIPS{let side=SPECULAR_SIDE>>mip;
        for y in 0..side{for x in 0..side{
            let d=direction(face,x,y,side);
            let c=match mip{0=>base_radiance(read,d),1=>convolve(&sample,d,8),2=>convolve(&sample,d,4),
                3=>convolve(&sample,d,1),_=>convolve(&sample,d,0)};
            peak=peak.max(c.max_element());specular.push(c);
        }}
    }}
    if !(peak>1e-5&&peak.is_finite()){return None;}
    Some((image(DIFFUSE_SIDE,1,encode(diffuse,peak)?),image(SPECULAR_SIDE,SPECULAR_MIPS,encode(specular,peak)?)))
}
/// Bevy 0.20.1 rotates the actual world sampling ray *by* the component quat
/// (and flips Z for its cube convention), hence publish world->canonical.
/// Only basis changes on observer/rebase/solar azimuth, not cube pixels.
pub(crate) fn world_to_cube(read:PaintedLightRead)->Option<Quat>{
    let radial=read.input.frame().ok()?;let sun=read.input.sun_direction(radial);
    let tangent=sun-radial.up*sun.dot(radial.up);
    let x=if tangent.length_squared()<1e-8{radial.east}else{tangent.try_normalize()?};
    let z=x.cross(radial.up).try_normalize()?;let x=radial.up.cross(z).try_normalize()?;
    let basis=Mat3::from_cols(x,radial.up,z);
    let rotation=Quat::from_mat3(&basis).normalize().inverse();rotation.is_finite().then_some(rotation)
}
