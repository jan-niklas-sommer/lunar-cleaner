//! E169: presentation-only, projection-space sky. No clock or lighting ownership.
//! The adapter supplies a validated radial frame, solar parameters and phase.
mod painted;
pub(crate) mod lighting;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    light::{NotShadowCaster, NotShadowReceiver},
    material::OpaqueRendererMethod,
    mesh::PrimitiveTopology,
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
pub use painted::{CLOUD_RELIEF, PAINTED_SHADER, PaintedRig, PaintedSky, SkyMood};
use painted::{MotionLatch, PaintedMaterial, load_relief};

/// Default opt-in background layer. Caller must add it to the desired perspective
/// camera's own RenderLayers; other cameras, minimaps etc. need not opt in.
pub const SKY_LAYER: usize = 29;
pub const SKY_SHADER: &str = "studio/e169/sky.wesl";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadialFrame {
    pub up: Vec3,
    pub east: Vec3,
    pub north: Vec3,
}
impl RadialFrame {
    /// East must be a nonparallel meridian tangent supplied by the world adapter.
    /// No longitude extraction or cross(global pole, up) singularity at poles.
    pub fn from_up_east(up: Vec3, east_hint: Vec3) -> Result<Self, &'static str> {
        // A finite vector can still overflow length_squared/dot. Fail closed,
        // not to a frame with NaNs. Normalize hints before angular tests.
        let checked_unit = |v: Vec3| {
            let square = v.length_squared();
            if !square.is_finite() || square < 1e-10 {
                None
            } else {
                v.try_normalize()
            }
        };
        let up = checked_unit(up).ok_or("invalid radial up")?;
        let east_hint = checked_unit(east_hint).ok_or("invalid east hint")?;
        let tangent = east_hint - up * up.dot(east_hint);
        let east = checked_unit(tangent)
            .ok_or("east parallel to radial up (supply a meridian tangent)")?;
        let north = checked_unit(up.cross(east)).ok_or("invalid north tangent")?;
        // Cross back once: projected near-parallel inputs can have a small
        // radial residue after subtraction in f32. Rebuild a truly tangent east.
        Ok(Self {
            up,
            east: north.cross(up),
            north,
        })
    }
}

/// All angles degrees; time is externally supplied normalized cycles, not a
/// simulation clock. Solar azimuth 0=north, +90=east.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyInput {
    pub radial_up: Vec3,
    pub east_hint: Vec3,
    pub latitude_deg: f32,
    pub sun_elevation_deg: f32,
    pub sun_azimuth_deg: f32,
    /// External local time, in days (wraps seamlessly at 1.0).
    pub day_phase: f32,
    /// External presentation animation phase, in cycles (wraps at 1.0).
    pub motion_phase: f32,
    /// Exposure-independent artistic intensity multiplier 0..=2.
    pub intensity: f32,
    /// External optical transmission 0..=1. Weather may lower this; no weather simulation.
    pub clarity: f32,
    /// External aurora amount 0..=1. Latitude and night gate it further.
    pub aurora_intensity: f32,
}
impl Default for SkyInput {
    fn default() -> Self {
        Self {
            radial_up: Vec3::Y,
            east_hint: Vec3::X,
            latitude_deg: 0.,
            sun_elevation_deg: 38.,
            sun_azimuth_deg: 24.,
            day_phase: 0.5,
            motion_phase: 0.,
            intensity: 1.,
            clarity: 1.,
            aurora_intensity: 1.,
        }
    }
}
impl SkyInput {
    pub fn frame(self) -> Result<RadialFrame, &'static str> {
        if ![
            self.latitude_deg,
            self.sun_elevation_deg,
            self.sun_azimuth_deg,
            self.day_phase,
            self.motion_phase,
            self.intensity,
            self.clarity,
            self.aurora_intensity,
        ]
        .into_iter()
        .all(f32::is_finite)
        {
            return Err("nonfinite sky input");
        }
        if self.latitude_deg.abs() > 90.
            || self.sun_elevation_deg.abs() > 90.
            || !(0. ..=2.).contains(&self.intensity)
            || !(0. ..=1.).contains(&self.clarity)
            || !(0. ..=1.).contains(&self.aurora_intensity)
        {
            return Err("latitude/elevation/intensity/clarity/aurora out of range");
        }
        RadialFrame::from_up_east(self.radial_up, self.east_hint)
    }
    pub fn sun_direction(self, frame: RadialFrame) -> Vec3 {
        let (s, c) = self.sun_elevation_deg.to_radians().sin_cos();
        let (az_s, az_c) = self.sun_azimuth_deg.rem_euclid(360.).to_radians().sin_cos();
        frame.up * s + (frame.east * az_s + frame.north * az_c) * c
    }
    pub fn lights(self) -> Result<SkyLightSample, &'static str> {
        let frame = self.frame()?;
        let e = self.sun_elevation_deg;
        let daylight = smooth(-10., 14., e);
        let sun = smooth(-3., 12., e);
        let golden = (1. - smooth(8., 40., e)) * smooth(-9., -1., e);
        // Existing rig chooses its own absolute lux and ambient fill. These
        // small independent samples are only applied by an explicit adapter.
        let sun_rgb = Vec3::new(1., 0.91, 0.76).lerp(Vec3::new(1., 0.47, 0.24), golden);
        let ambient_rgb = Vec3::new(0.43, 0.59, 0.94)
            .lerp(Vec3::new(0.64, 0.82, 1.), daylight)
            .lerp(Vec3::new(0.93, 0.60, 0.57), golden * 0.34);
        Ok(SkyLightSample {
            direction_to_sun: self.sun_direction(frame),
            sun_color: LinearRgba::new(sun_rgb.x, sun_rgb.y, sun_rgb.z, 1.),
            sun_multiplier: sun * self.intensity * (0.2 + 0.8 * self.clarity),
            ambient_color: LinearRgba::new(ambient_rgb.x, ambient_rgb.y, ambient_rgb.z, 1.),
            ambient_multiplier: (0.95 + 1.25 * daylight) * self.intensity,
        })
    }
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let v = ((x - a) / (b - a)).clamp(0., 1.);
    v * v * (3. - 2. * v)
}
#[derive(Clone, Copy, Debug)]
pub struct SkyLightSample {
    pub direction_to_sun: Vec3,
    pub sun_color: LinearRgba,
    pub sun_multiplier: f32,
    pub ambient_color: LinearRgba,
    pub ambient_multiplier: f32,
}

/// The plugin does not add, remove, tint, rotate or reconfigure sun/ambient,
/// existing Skybox, camera RenderLayers, exposure, fog or clock. Disabled by
/// default. Caller owns the existing rig and any opt-in light adapter.
#[derive(Resource, Clone, Debug)]
pub struct SkyPresentation {
    pub enabled: bool,
    pub input: SkyInput,
    /// freeze coherent aurora/cloud/star phase, no flashing or random resampling
    pub reduced_motion: bool,
    /// Set prior to startup. Layer intentional and configurable for integration.
    pub layer: usize,
}
impl Default for SkyPresentation {
    fn default() -> Self {
        Self {
            enabled: false,
            input: SkyInput::default(),
            reduced_motion: false,
            layer: SKY_LAYER,
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct SkyMaterial {
    // All vec4 to keep uniform layout clear for every supported GPU.
    #[uniform(0)]
    up: Vec4,
    #[uniform(0)]
    east: Vec4,
    #[uniform(0)]
    north: Vec4,
    #[uniform(0)]
    sun: Vec4,
    #[uniform(0)]
    params: Vec4,
    #[uniform(0)]
    phase: Vec4,
}
impl SkyMaterial {
    fn from_state(s: &SkyPresentation) -> Result<Self, &'static str> {
        let i = s.input;
        let f = i.frame()?;
        let motion = if s.reduced_motion {
            0.
        } else {
            i.motion_phase.rem_euclid(1.) * std::f32::consts::TAU
        };
        let day = i.day_phase.rem_euclid(1.) * std::f32::consts::TAU;
        Ok(Self {
            up: f.up.extend(0.),
            east: f.east.extend(0.),
            north: f.north.extend(0.),
            sun: i.sun_direction(f).extend(i.sun_elevation_deg),
            params: Vec4::new(i.latitude_deg, i.intensity, i.clarity, i.aurora_intensity),
            phase: Vec4::new(motion.sin(), motion.cos(), day.sin(), day.cos()),
        })
    }
}
impl Material for SkyMaterial {
    fn vertex_shader() -> ShaderRef {
        SKY_SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SKY_SHADER.into()
    }
    fn opaque_render_method(&self) -> OpaqueRendererMethod {
        OpaqueRendererMethod::Forward
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}
/// Exactly one projection-space mesh for both the legacy and approved painted sky.
#[derive(Component)]
pub struct StudioSkyBackground;

#[derive(Default)]
struct SkyCache {
    previous_variant: Option<bool>,
    original: Option<Handle<SkyMaterial>>,
    painted: Option<Handle<PaintedMaterial>>,
    relief: Option<Handle<Image>>,
    motion: MotionLatch,
}

/// Only optional native lighting readers order against this actual existing
/// publication; historical E169/E235 default ordering is unchanged.
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(crate) struct SkyBackgroundReady;
/// Current actual painted optical inputs after the existing background owner.
/// No captured pixels/second camera; high-frequency clouds are not inferred.
#[derive(Clone,Copy)]
pub(crate) struct PaintedLightRead {pub input:SkyInput,pub art:PaintedSky}
pub(crate) struct PaintedCloudRead {pub sky:PaintedLightRead,pub relief:Handle<Image>,pub motion:Vec2}
fn current_painted(world:&mut World)->Option<PaintedCloudRead>{
    let (input,layer,art)={let s=world.get_resource::<SkyPresentation>()?;
        if !s.enabled{return None;}(s.input,s.layer,*world.get_resource::<PaintedSky>()?)};
    if art.orbit!=0.||input.intensity<=0.||input.frame().is_err()||art.validate().is_err(){return None;}
    let mut q=world.query_filtered::<Entity,With<StudioSkyBackground>>();
    let entity=q.single(world).ok()?;
    if world.get::<Visibility>(entity)!=Some(&Visibility::Visible)
        ||!world.get::<InheritedVisibility>(entity).is_some_and(|v|v.get())
        ||world.get::<ChildOf>(entity).is_some()
        ||!world.get::<RenderLayers>(entity).is_some_and(|l|l.intersects(&RenderLayers::layer(layer)))
        ||world.get::<MeshMaterial3d<SkyMaterial>>(entity).is_some(){return None;}
    let handle=&world.get::<MeshMaterial3d<PaintedMaterial>>(entity)?.0;
    let material=world.get_resource::<Assets<PaintedMaterial>>()?.get(handle)?;
    if !material.light_matches(input,art){return None;}
    let relief=material.relief_handle();let server=world.get_resource::<AssetServer>()?;
    if !server.is_loaded_with_dependencies(relief.id())||!server.get_path(relief.id())
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==std::path::Path::new(CLOUD_RELIEF))
        ||world.get_resource::<Assets<Image>>()?.get(relief).is_none(){return None;}
    Some(PaintedCloudRead{sky:PaintedLightRead{input,art},relief:relief.clone(),motion:material.published_motion()})
}
pub(crate) fn current_painted_light(world:&mut World)->Option<PaintedLightRead>{Some(current_painted(world)?.sky)}
/// Current actual original relief handle and actual displayed motion --
/// use the same validated painted sky witness, not a local replacement image.
pub(crate) fn current_painted_cloud(world:&mut World)->Option<PaintedCloudRead>{
    let read=current_painted(world)?;
    (read.motion.is_finite()&&(read.motion.length_squared()-1.).abs()<1e-4).then_some(read)
}
pub struct StudioSkyPlugin;
impl Plugin for StudioSkyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkyPresentation>()
            .add_plugins((
                MaterialPlugin::<SkyMaterial>::default(),
                MaterialPlugin::<PaintedMaterial>::default(),
            ))
            .add_systems(Startup, spawn_background)
            .add_systems(PostUpdate, update_background.in_set(SkyBackgroundReady));
    }
}
fn spawn_background(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    s: Res<SkyPresentation>,
) {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    // Clip-space oversized triangle, independent of world origin/camera
    // translation, no cube/UV seam, no near/far/curvature clipping.
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-1., -1., 0.], [3., -1., 0.], [-1., 3., 0.]],
    );

    commands.spawn((
        Name::new("Studio E169 atmosphere background"),
        StudioSkyBackground,
        Mesh3d(meshes.add(mesh)),
        Transform::IDENTITY,
        Visibility::Hidden,
        RenderLayers::layer(s.layer),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
}
#[allow(clippy::too_many_arguments)]
fn update_background(
    mut commands: Commands,
    s: Res<SkyPresentation>,
    art: Option<Res<PaintedSky>>,
    server: Res<AssetServer>,
    mut originals: ResMut<Assets<SkyMaterial>>,
    mut paintings: ResMut<Assets<PaintedMaterial>>,
    mut cache: Local<SkyCache>,
    mut sky: Query<(Entity, &mut Visibility), With<StudioSkyBackground>>,
) {
    let painted = art.is_some();
    let changed = cache.previous_variant != Some(painted);
    if !changed && !s.is_changed() && !art.as_ref().is_some_and(|p| p.is_changed()) {
        return;
    }
    let Ok((entity, mut visibility)) = sky.single_mut() else {
        return;
    };
    cache.previous_variant = Some(painted);
    if !s.enabled || art.as_ref().is_some_and(|p| p.orbit == 1.) {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    }
    if let Some(art) = art {
        if let Err(detail) = art.validate().and_then(|_| s.input.frame().map(|_| ())) {
            warn!("E235 sky off: {detail}");
            visibility.set_if_neq(Visibility::Hidden);
            return;
        }
        let relief = cache
            .relief
            .get_or_insert_with(|| load_relief(&server))
            .clone();
        let phase = cache.motion.sample(s.input.motion_phase, s.reduced_motion);
        let Ok(material) = PaintedMaterial::from_state(&s, *art, phase, relief) else {
            return;
        };
        let handle = if let Some(handle) = cache.painted.as_ref() {
            if let Some(mut old) = paintings.get_mut(handle) {
                *old = material;
            }
            handle.clone()
        } else {
            let handle = paintings.add(material);
            cache.painted = Some(handle.clone());
            handle
        };
        // At end of this schedule, this is the only material on the one E169 mesh.
        if changed || *visibility != Visibility::Visible {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<SkyMaterial>>()
                .insert(MeshMaterial3d(handle));
        }
    } else {
        let mat = match SkyMaterial::from_state(&s) {
            Ok(m) => m,
            Err(detail) => {
                warn!("E169 sky off: {detail}");
                visibility.set_if_neq(Visibility::Hidden);
                return;
            }
        };
        let handle = if let Some(handle) = cache.original.as_ref() {
            if let Some(mut old) = originals.get_mut(handle) {
                *old = mat;
            }
            handle.clone()
        } else {
            let h = originals.add(mat);
            cache.original = Some(h.clone());
            h
        };
        if changed || *visibility != Visibility::Visible {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<PaintedMaterial>>()
                .insert(MeshMaterial3d(handle));
        }
    }
    visibility.set_if_neq(Visibility::Visible);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_poles_and_equator() {
        for up in [Vec3::Y, -Vec3::Y, Vec3::Z, Vec3::new(0., 0.3, 1.)] {
            let f = RadialFrame::from_up_east(up, Vec3::X).unwrap();
            assert!(f.up.dot(f.east).abs() < 1e-6);
            assert!(f.north.dot(f.east).abs() < 1e-6);
            assert!(f.north.dot(f.up).abs() < 1e-6);
            let mut s = SkyInput {
                radial_up: up,
                ..default()
            };
            for e in [-90., -28., 0., 12., 90.] {
                s.sun_elevation_deg = e;
                assert!((s.sun_direction(f).dot(f.up) - e.to_radians().sin()).abs() < 1e-6);
                assert!(s.lights().is_ok());
            }
        }
        assert!(RadialFrame::from_up_east(Vec3::Y, Vec3::Y).is_err());
    }
    #[test]
    fn cyclic_phase_and_reduction() {
        let mut s = SkyPresentation {
            enabled: true,
            ..default()
        };
        s.input.motion_phase = 0.;
        s.input.day_phase = 0.;
        let first = SkyMaterial::from_state(&s).unwrap().phase;
        s.input.motion_phase = 1.;
        s.input.day_phase = 1.;
        assert!((first - SkyMaterial::from_state(&s).unwrap().phase).length() < 1e-6);
        s.reduced_motion = true;
        s.input.motion_phase = 0.731;
        assert!((first - SkyMaterial::from_state(&s).unwrap().phase).length() < 1e-6);
    }
    #[test]
    fn invalid_input_fails_visible_path() {
        assert!(!SkyPresentation::default().enabled);
        let i = SkyInput {
            latitude_deg: 91.,
            ..default()
        };
        assert!(i.frame().is_err());
        let i = SkyInput {
            intensity: f32::NAN,
            ..default()
        };
        assert!(i.lights().is_err());
    }
    #[test]
    fn horizon_light_continuity() {
        let mut prev: Option<(f32, f32)> = None;
        for n in 0..=1800 {
            let i = SkyInput {
                sun_elevation_deg: -90. + n as f32 * 0.1,
                ..default()
            };
            let v = i.lights().unwrap();
            if let Some((sun, amb)) = prev {
                assert!((v.sun_multiplier - sun).abs() < 0.02);
                assert!((v.ambient_multiplier - amb).abs() < 0.02);
            }
            prev = Some((v.sun_multiplier, v.ambient_multiplier));
        }
    }
}
