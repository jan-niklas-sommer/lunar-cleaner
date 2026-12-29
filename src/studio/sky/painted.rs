//! E235: controls for the approved relief painting, selected by inserting PaintedSky.
//! Input only: no clock, weather events, camera components or light systems.
use super::{SkyInput, SkyPresentation, smooth};
use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

pub const PAINTED_SHADER: &str = "studio/skybox-probe/painted.wesl";
pub const CLOUD_RELIEF: &str = "studio/skybox-probe/cloud-relief.png";

/// Optional alongside SkyPresentation; absence selects the original E169 program.
/// All three parameters are continuous, normalized and supplied by the caller.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct PaintedSky {
    /// R3 relief bank cover, not precipitation or simulation state.
    pub cloud_cover: f32,
    /// Optical night fraction. The approved aurora is also gated by latitude.
    pub night: f32,
    /// 0 = full atmosphere, 1 = leave the original per-camera skybox untouched.
    pub orbit: f32,
}
impl PaintedSky {
    pub fn validate(self) -> Result<(), &'static str> {
        if [self.cloud_cover, self.night, self.orbit]
            .into_iter()
            .all(|v| (0.0..=1.0).contains(&v))
        {
            Ok(())
        } else {
            Err("nonfinite or out-of-range painted sky control")
        }
    }

    /// Use the E126/E127 solar frame; a snow front may arrive at any time of day.
    /// The caller normalizes altitude to orbit; no planet size or world origin assumed.
    pub fn from_weather(
        input: SkyInput,
        cloud_cover: f32,
        orbit: f32,
    ) -> Result<Self, &'static str> {
        input.frame()?;
        let sky = Self {
            cloud_cover,
            night: 1.0 - smooth(-19.0, -3.0, input.sun_elevation_deg),
            orbit,
        };
        sky.validate()?;
        Ok(sky)
    }

    /// Crossfade visual controls only; the authoritative sun and tangent frame come
    /// independently from SkyInput. No interpolation of azimuth across a wrap here.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            cloud_cover: self.cloud_cover.lerp(other.cloud_cover, t),
            night: self.night.lerp(other.night, t),
            orbit: self.orbit.lerp(other.orbit, t),
        }
    }
}

/// Four fixtures calibrated against the native R3 photographs. A runtime adapter
/// may apply these snapshots for manual preview; never replace the real world clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyMood {
    ClearIceDay,
    ApricotEvening,
    SnowFront,
    PolarNight,
}

/// Calibration swatches only. The caller owns the one production light rig.
#[derive(Clone, Copy, Debug)]
pub struct PaintedRig {
    pub key_lux: f32,
    pub fill_brightness: f32,
    pub key_color: Color,
    pub fill_color: Color,
}
impl SkyMood {
    pub fn reference(self) -> (SkyInput, PaintedSky) {
        let (elev, azimuth, day_phase, cloud_cover, night, clarity) = match self {
            Self::ClearIceDay => (47., -38., 0.53, 0.05, 0., 0.98),
            Self::ApricotEvening => (6., -17., 0.76, 0.05, 0., 0.97),
            Self::SnowFront => (22., -28., 0.53, 0.91, 0., 0.52),
            Self::PolarNight => (-20., -22., 0.02, 0., 1., 0.99),
        };
        (
            SkyInput {
                latitude_deg: 68.,
                sun_elevation_deg: elev,
                sun_azimuth_deg: azimuth,
                day_phase,
                motion_phase: 0.19,
                clarity,
                ..default()
            },
            PaintedSky {
                cloud_cover,
                night,
                orbit: 0.,
            },
        )
    }

    pub fn reference_rig(self) -> PaintedRig {
        let (key_lux, fill_brightness, [r, g, b], [fr, fg, fb]) = match self {
            Self::ClearIceDay => (10500., 3200., [255, 232, 191], [196, 222, 239]),
            Self::ApricotEvening => (7500., 2400., [255, 173, 116], [207, 183, 211]),
            Self::SnowFront => (1700., 3000., [223, 234, 244], [190, 215, 233]),
            Self::PolarNight => (750., 780., [139, 179, 217], [145, 181, 208]),
        };
        PaintedRig {
            key_lux,
            fill_brightness,
            key_color: Color::srgb_u8(r, g, b),
            fill_color: Color::srgb_u8(fr, fg, fb),
        }
    }
}

/// When reducing motion mid-drift, freeze at the last displayed position rather
/// than resetting the clouds by a frame. A cold start uses the supplied phase.
#[derive(Default)]
pub(super) struct MotionLatch(Option<f32>);
impl MotionLatch {
    pub(super) fn sample(&mut self, phase: f32, reduced: bool) -> f32 {
        if !reduced || self.0.is_none() {
            self.0 = Some(phase.rem_euclid(1.));
        }
        self.0.unwrap_or_default() * std::f32::consts::TAU
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(super) struct PaintedMaterial {
    #[uniform(0)]
    east: Vec4,
    #[uniform(0)]
    up: Vec4,
    #[uniform(0)]
    north: Vec4,
    #[uniform(0)]
    sun: Vec4,
    #[uniform(0)]
    art: Vec4,
    #[uniform(0)]
    time: Vec4,
    #[texture(1)]
    #[sampler(2)]
    relief: Handle<Image>,
}
impl PaintedMaterial {
    /// Low-frequency lighting must belong to this exact currently published
    /// approved background, not merely a caller's requested mood resource.
    pub(super) fn light_matches(&self,i:SkyInput,p:PaintedSky)->bool {
        let Ok(f)=i.frame()else{return false;};
        p.validate().is_ok()&&self.east==f.east.extend(0.)&&self.up==f.up.extend(0.)
            &&self.north==f.north.extend(0.)&&self.sun==i.sun_direction(f).extend(i.sun_elevation_deg)
            &&self.art==Vec4::new(p.cloud_cover,p.night,i.latitude_deg,i.intensity)
            &&self.time.z==1.-i.aurora_intensity&&self.time.w==p.orbit
    }
    pub(super) fn relief_handle(&self)->&Handle<Image>{&self.relief}
    // Exactly the same latched motion actually published to the original
    // background, including its reduced-motion freeze. Not a second clock.
    pub(super) fn published_motion(&self)->Vec2{Vec2::new(self.time.x,self.time.y)}
    pub(super) fn from_state(
        s: &SkyPresentation,
        p: PaintedSky,
        motion: f32,
        relief: Handle<Image>,
    ) -> Result<Self, &'static str> {
        let i = s.input;
        let f = i.frame()?;
        p.validate()?;
        Ok(Self {
            east: f.east.extend(0.),
            up: f.up.extend(0.),
            north: f.north.extend(0.),
            sun: i.sun_direction(f).extend(i.sun_elevation_deg),
            art: Vec4::new(p.cloud_cover, p.night, i.latitude_deg, i.intensity),
            // z is *suppression*, so the original R3 fixtures (z=0,w=0) are unchanged.
            time: Vec4::new(motion.sin(), motion.cos(), 1. - i.aurora_intensity, p.orbit),
            relief,
        })
    }
}
pub(super) fn load_relief(server: &AssetServer) -> Handle<Image> {
    server
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.is_srgb = false;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::ClampToEdge,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(CLOUD_RELIEF)
}
impl Material for PaintedMaterial {
    fn vertex_shader() -> ShaderRef {
        PAINTED_SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        PAINTED_SHADER.into()
    }
    // Source-over the actual camera's native skybox; don't fake or duplicate the cubemap.
    // Always use the same pipeline during ascent/descent so altitude cannot trigger
    // a mid-transition material recompile or a one-frame clear-color flash.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    // Back-to-front sorted transparency: the infinite background precedes particles/glass.
    fn depth_bias(&self) -> f32 {
        -1e20
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reduction_latches_last_visible_phase_even_across_wrap() {
        let mut latch = MotionLatch::default();
        let initial = latch.sample(1.37, false);
        assert_eq!(latch.sample(0.52, true), initial);
        assert_eq!(latch.sample(1.94, true), initial);
        assert_ne!(latch.sample(2.5, false), initial);
        let mut cold = MotionLatch::default();
        let start = cold.sample(-0.2, true);
        assert_eq!(cold.sample(0.3, true), start);
        assert!((start - 0.8 * std::f32::consts::TAU).abs() < 2e-6);
    }
    #[test]
    fn approved_ground_uniforms_preserve_reference_channels() {
        for (m, cover, night) in [
            (SkyMood::ClearIceDay, 0.05, 0.),
            (SkyMood::ApricotEvening, 0.05, 0.),
            (SkyMood::SnowFront, 0.91, 0.),
            (SkyMood::PolarNight, 0., 1.),
        ] {
            let (i, a) = m.reference();
            let phase = i.motion_phase * std::f32::consts::TAU;
            let mat = PaintedMaterial::from_state(
                &SkyPresentation {
                    input: i,
                    ..default()
                },
                a,
                phase,
                Handle::default(),
            )
            .unwrap();
            assert_eq!(mat.art, Vec4::new(cover, night, 68., 1.));
            assert_eq!(mat.time, Vec4::new(phase.sin(), phase.cos(), 0., 0.));
            assert!(mat.sun.is_finite() && mat.north.is_finite());
        }
    }
}
