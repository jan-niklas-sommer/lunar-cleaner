//! E176 presentation-only weather. No clock, zones, thaw simulation, saves,
//! player control or global light ownership. Inputs are supplied by E126/E127.
//! Only our own fog volume, two bounded particle meshes, and optical samples.
mod density;
mod particles;
use super::sky::RadialFrame;
use bevy::{
    camera::visibility::{NoFrustumCulling, RenderLayers},
    light::{FogVolume, NotShadowCaster, NotShadowReceiver, VolumetricFog},
    prelude::*,
    render::render_resource::{AsBindGroup,TextureDimension,TextureFormat},
    shader::ShaderRef,
};
use density::{VolumeProfile, density_image};
pub(crate) use density::{TERRAIN_POINTS,TERRAIN_SIDE};

pub const WEATHER_LAYER: usize = 28;
pub const MAX_SHELTERS: usize = 8;
pub const PRECIP_SHADER: &str = "studio/e176/precip.wesl";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WeatherQuality {
    /// Thin spherical-ground-following density slab, ten genuine ray steps.
    GroundLow,
    /// Higher heterogeneous storm volume, 32 genuine ray steps.
    #[default]
    VolumeHigh,
}
impl WeatherQuality {
    pub const fn ray_steps(self) -> u32 {
        match self {
            Self::GroundLow => 10,
            Self::VolumeHigh => 32,
        }
    }
    pub const fn capacity(self) -> (usize, usize) {
        match self {
            Self::GroundLow => (280, 220),
            Self::VolumeHigh => (900, 650),
        }
    }
}
/// Static local region dimensions in metres. Only density texture regeneration
/// on an actual change; this is a visual footprint, not a zone or melt rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherGeometry {
    pub half_east_m: f32,
    pub half_south_m: f32,
    pub planet_radius_m: f32,
}
impl Default for WeatherGeometry {
    fn default() -> Self {
        Self {
            half_east_m: 58.,
            half_south_m: 58.,
            planet_radius_m: 320.,
        }
    }
}
impl WeatherGeometry {
    fn valid(self) -> bool {
        let r = self.planet_radius_m;
        let x = self.half_east_m;
        let z = self.half_south_m;
        [r, x, z].into_iter().all(f32::is_finite)
            && (8. ..=500.).contains(&x)
            && (8. ..=500.).contains(&z)
            && r > 2.0 * x.hypot(z)
    }
    /// Spherical surface height relative to the tangent origin (same units).
    pub fn surface_y(self, x: f32, z: f32) -> f32 {
        // Stable difference of square roots, avoiding subtracting large radii.
        let rr = x.hypot(z) / self.planet_radius_m;
        -(x * x + z * z) / (self.planet_radius_m * (1. + (1. - rr * rr).max(0.).sqrt()))
    }
}
/// Shielding volumes specified by gameplay adapter in the tangent frame (E,S,+Y).
/// AABB aligned to local east/up/south. Particle quad bounds are excluded as
/// well as their centers, so streaks do not cut through roof or wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShelterBox {
    pub center_local: Vec3,
    pub half_extents: Vec3,
}
impl ShelterBox {
    fn valid(self) -> bool {
        self.center_local.is_finite()
            && self.half_extents.is_finite()
            && self.half_extents.min_element() > 0.
            && self.half_extents.max_element() < 100_000.
    }
    pub fn excludes(self, p: Vec3, margin: f32) -> bool {
        (p - self.center_local)
            .abs()
            .cmple(self.half_extents + Vec3::splat(margin))
            .all()
    }
}
/// Validated input for one weather view in the existing floating origin.
/// Time is external presentation seconds; no accumulation in the module.
/// Wind is the external world vector in m/s.
#[derive(Clone, Debug, PartialEq)]
pub struct WeatherInput {
    pub origin_world: Vec3,
    pub radial_up_world: Vec3,
    pub east_hint_world: Vec3,
    pub camera_world: Vec3,
    pub camera_right_world: Vec3,
    pub camera_up_world: Vec3,
    pub wind_world_mps: Vec3,
    pub visual_time_s: f64,
    pub fog: f32,
    pub snow: f32,
    pub ice_rain: f32,
    pub storm: f32,
    /// Host-provided slow, bounded lightning envelope (0..1). No random strikes.
    pub thunder_flash: f32,
    /// False in sealed interiors: disables all our volume, precipitation and flash.
    pub exterior: bool,
    pub shelters: Vec<ShelterBox>,
}
impl Default for WeatherInput {
    fn default() -> Self {
        Self {
            origin_world: Vec3::ZERO,
            radial_up_world: Vec3::Y,
            east_hint_world: Vec3::X,
            camera_world: Vec3::new(0., 2.5, 4.),
            camera_right_world: Vec3::X,
            camera_up_world: Vec3::Y,
            wind_world_mps: Vec3::ZERO,
            visual_time_s: 0.,
            fog: 0.,
            snow: 0.,
            ice_rain: 0.,
            storm: 0.,
            thunder_flash: 0.,
            exterior: true,
            shelters: Vec::new(),
        }
    }
}
#[derive(Resource, Clone, Debug)]
pub struct WeatherPresentation {
    pub enabled: bool,
    pub quality: WeatherQuality,
    pub precipitation: bool,
    pub reduced_motion: bool,
    pub reduce_flashes: bool,
    /// Dedicated camera RenderLayers bit, configured before Startup.
    pub layer: usize,
    pub geometry: WeatherGeometry,
    pub input: WeatherInput,
}
impl Default for WeatherPresentation {
    fn default() -> Self {
        Self {
            enabled: false,
            quality: WeatherQuality::VolumeHigh,
            precipitation: true,
            reduced_motion: false,
            reduce_flashes: false,
            layer: WEATHER_LAYER,
            geometry: default(),
            input: default(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherOptics {
    pub sky_clarity: f32,
    pub sky_gain: f32,
    pub flash: f32,
    pub sun_key_multiplier: f32,
    pub ambient_multiplier: f32,
}
impl Default for WeatherOptics {
    fn default() -> Self {
        Self {
            sky_clarity: 1.,
            sky_gain: 1.,
            flash: 0.,
            sun_key_multiplier: 1.,
            ambient_multiplier: 1.,
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Validated {
    pub frame: RadialFrame,
    pub camera_local: Vec3,
    pub right: Vec3,
    pub view_up: Vec3,
    pub wind_local: Vec3,
    pub time: f64,
}
impl Validated {
    pub fn vector_world(self, v: Vec3) -> Vec3 {
        self.frame.east * v.x + self.frame.up * v.y - self.frame.north * v.z
    }
}
impl WeatherPresentation {
    pub fn active(&self) -> bool {
        self.enabled && self.input.exterior
    }
    pub fn optics(&self) -> WeatherOptics {
        if !self.active() || self.validate().is_err() {
            return WeatherOptics::default();
        }
        let i = &self.input;
        // Smooth saturating envelope, capped at 0.18 optical gain. No global
        // lighting edit, no hard screen overlay and absolutely no flash if off.
        let flash = if self.reduce_flashes {
            0.
        } else {
            smooth01(i.thunder_flash) * i.storm
        };
        WeatherOptics {
            sky_clarity: 1. - (0.52 * i.storm + 0.20 * i.fog).min(0.76),
            sky_gain: (1. - 0.42 * i.storm) * (1. + 0.18 * flash),
            flash,
            sun_key_multiplier: 1. - 0.65 * i.storm,
            ambient_multiplier: 1. + 0.13 * i.storm,
        }
    }
    /// An opt-in explicit camera adapter request, nothing is inserted into
    /// existing Camera3d by this module. Caller owns/restores its old setting.
    pub fn fog_view(&self) -> Option<VolumetricFog> {
        if !self.active() || self.validate().is_err() || self.input.fog <= 0.0001 {
            return None;
        }
        Some(VolumetricFog {
            ambient_color: Color::srgb(0.68, 0.83, 0.96),
            ambient_intensity: 0.64,
            jitter: 0.,
            step_count: self.quality.ray_steps(),
        })
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        self.validated().map(|_| ())
    }
    pub(crate) fn validated(&self) -> Result<Validated, &'static str> {
        let i = &self.input;
        if !self.geometry.valid() {
            return Err("invalid visual region dimensions/radius");
        }
        for v in [
            i.origin_world,
            i.radial_up_world,
            i.east_hint_world,
            i.camera_world,
            i.camera_right_world,
            i.camera_up_world,
            i.wind_world_mps,
        ] {
            if !v.is_finite() || !v.length_squared().is_finite() {
                return Err("nonfinite visual frame or vector");
            }
        }
        if !i.visual_time_s.is_finite() || i.visual_time_s.abs() > 1.0e12 {
            return Err("invalid external presentation time");
        }
        if ![i.fog, i.snow, i.ice_rain, i.storm, i.thunder_flash]
            .into_iter()
            .all(|v| v.is_finite() && (0. ..=1.).contains(&v))
        {
            return Err("weather amount outside 0..1");
        }
        if i.shelters.len() > MAX_SHELTERS || i.shelters.iter().any(|b| !b.valid()) {
            return Err("invalid shelter shapes/count");
        }
        let frame = RadialFrame::from_up_east(i.radial_up_world, i.east_hint_world)?;
        let right = i
            .camera_right_world
            .try_normalize()
            .ok_or("invalid camera right")?;
        let view_up = (i.camera_up_world - right * right.dot(i.camera_up_world))
            .try_normalize()
            .ok_or("invalid camera up")?;
        let local = |v: Vec3| Vec3::new(v.dot(frame.east), v.dot(frame.up), -v.dot(frame.north));
        let camera_local = local(i.camera_world - i.origin_world);
        if !camera_local.is_finite() {
            return Err("invalid camera position relative to patch");
        }
        let wind_local = local(i.wind_world_mps);
        Ok(Validated {
            frame,
            camera_local,
            right,
            view_up,
            wind_local,
            time: if self.reduced_motion {
                0.
            } else {
                i.visual_time_s
            },
        })
    }
}
pub(crate) fn smooth01(x: f32) -> f32 {
    let v = x.clamp(0., 1.);
    v * v * (3. - 2. * v)
}
pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    smooth01((x - a) / (b - a))
}
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct WeatherFxStats {
    pub fog_volumes: u32,
    pub snow_quads: usize,
    pub rain_quads: usize,
    pub excluded_shelter: usize,
    pub fog_steps: u32,
    pub effective_flash: f32,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct PrecipMaterial {
    // x: 0 snow, 1 rain; remainder reserved for future style without new binding.
    #[uniform(0)]
    kind: Vec4,
}
impl Material for PrecipMaterial {
    fn fragment_shader() -> ShaderRef {
        PRECIP_SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}
/// Optional native terrain witness for the same existing High E176 owner.
/// The grid is an actual fixed body-anchored local height sample. Its pose is
/// freshly reprojected in the *current* render frame; no camera/particle clock.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct TerrainFogPatch {
    revision:u64,geometry:WeatherGeometry,heights:[f32;TERRAIN_POINTS],
    origin_world:Vec3,frame:RadialFrame,observed_origin:Vec3,
}
impl TerrainFogPatch {
    pub(crate) fn new(revision:u64,geometry:WeatherGeometry,heights:[f32;TERRAIN_POINTS],origin_world:Vec3,
        up_world:Vec3,east_world:Vec3,observed_origin:Vec3)->Option<Self>{
        if revision==0||!origin_world.is_finite()||!observed_origin.is_finite()
            ||origin_world.distance(observed_origin)> (geometry.half_east_m.min(geometry.half_south_m)*0.34).max(3.){return None;}
        let frame=RadialFrame::from_up_east(up_world,east_world).ok()?;
        density::terrain_profile(geometry,&heights)?;
        Some(Self{revision,geometry,heights,origin_world,frame,observed_origin})
    }
    fn current(self,s:&WeatherPresentation)->bool{
        s.quality==WeatherQuality::VolumeHigh&&s.geometry==self.geometry&&s.input.origin_world==self.observed_origin
            &&s.input.fog>0.0001
    }
}
#[derive(Resource,Default)]
pub(crate) struct TerrainFogInput(pub Option<TerrainFogPatch>);

#[derive(Resource)]
struct Runtime {
    snow: Entity,
    rain: Entity,
    snow_mesh: Handle<Mesh>,
    rain_mesh: Handle<Mesh>,
    low_density: Handle<Image>,
    high_density: Handle<Image>,
    // Only while the explicit terrain candidate is active: original CPU bytes
    // for exact restoration and subsequent in-place vertical resampling.
    high_original: Option<Vec<u8>>,
    terrain_density: Option<(u64,VolumeProfile)>,
    geometry: WeatherGeometry,
    volume: Option<Entity>,
    presented: bool,
}
/// Native candidates may update the existing WeatherPresentation before
/// this single owner consumes it. Studio/default users keep their old route.
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub struct WeatherFxSync;

/// The exact existing E176 High density resource and its single fog entity.
/// None means no current original runtime/texture; Some(None) means the
/// ready original owner has not spawned a FogVolume yet. No GPU proof or
/// additional density allocation is implied by this immutable read.
pub(crate) fn high_fog_owner_read(world:&World,geometry:WeatherGeometry)->Option<Option<Entity>>{
    let rt=world.get_resource::<Runtime>()?;
    if rt.geometry!=geometry||!geometry.valid(){return None;}
    let images=world.get_resource::<Assets<Image>>()?;let high=images.get(&rt.high_density)?;
    let dims=VolumeProfile::new(geometry,WeatherQuality::VolumeHigh).dims;
    let descriptor=&high.texture_descriptor;
    if descriptor.dimension!=TextureDimension::D3||descriptor.format!=TextureFormat::R8Unorm
        ||descriptor.size.width!=dims.x||descriptor.size.height!=dims.y||descriptor.size.depth_or_array_layers!=dims.z
        ||descriptor.mip_level_count!=1||descriptor.sample_count!=1
        ||high.data.as_ref().is_none_or(|d|d.len()!=(dims.x*dims.y*dims.z)as usize){return None;}
    if rt.volume.is_some_and(|e|world.get::<FogVolume>(e).is_none()||world.get::<ChildOf>(e).is_some()){return None;}
    Some(rt.volume)
}
/// Exact E264 bounded decorative scalar, from the actual externally
/// supplied weather/whiteout/shelter sample. No new clock or atmosphere.
/// Native keeps its own distance-fog optical baseline on all profiles.
pub(crate) fn bounded_native_fog(fog:f32,outside:f32,shelter:f32)->Option<f32>{
    if [fog,outside,shelter].into_iter().any(|v|!v.is_finite()||!(0. ..=1.).contains(&v)){return None;}
    Some(fog.max(outside*0.65)*(1.-shelter)*0.32)
}

pub struct StudioWeatherPlugin;
impl Plugin for StudioWeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeatherPresentation>()
            .init_resource::<WeatherFxStats>()
            .add_plugins(MaterialPlugin::<PrecipMaterial>::default())
            .add_systems(Startup, setup)
            .add_systems(PostUpdate, update.in_set(WeatherFxSync));
    }
}
fn setup(
    mut commands: Commands,
    s: Res<WeatherPresentation>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<PrecipMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let geo = if s.geometry.valid() {
        s.geometry
    } else {
        WeatherGeometry::default()
    };
    let low = images.add(density_image(geo, WeatherQuality::GroundLow));
    let high = images.add(density_image(geo, WeatherQuality::VolumeHigh));
    let mut spawn = |kind: f32| {
        let handle = meshes.add(particles::empty_mesh());
        let e = commands
            .spawn((
                Name::new(if kind == 0. {
                    "E176 snow"
                } else {
                    "E176 ice rain"
                }),
                Mesh3d(handle.clone()),
                MeshMaterial3d(mats.add(PrecipMaterial {
                    kind: Vec4::new(kind, 0., 0., 0.),
                })),
                Transform::IDENTITY,
                Visibility::Hidden,
                RenderLayers::layer(s.layer),
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        (e, handle)
    };
    let (snow, snow_mesh) = spawn(0.);
    let (rain, rain_mesh) = spawn(1.);
    commands.insert_resource(Runtime {
        snow,
        rain,
        snow_mesh,
        rain_mesh,
        low_density: low,
        high_density: high,
        high_original:None,terrain_density:None,
        geometry: geo,
        volume: None,
        presented: false,
    });
}
fn clear_own(commands: &mut Commands, rt: &mut Runtime, stats: &mut WeatherFxStats) {
    if let Some(e) = rt.volume.take() {
        commands.entity(e).despawn();
    }
    if rt.presented {
        commands.entity(rt.snow).insert(Visibility::Hidden);
        commands.entity(rt.rain).insert(Visibility::Hidden);
        rt.presented = false;
        *stats = WeatherFxStats::default();
    }
}
fn restore_terrain(rt:&mut Runtime,images:&mut Assets<Image>){
    if let Some(bytes)=rt.high_original.take(){
        if let Some(mut image)=images.get_mut(&rt.high_density){image.data=Some(bytes);}
    }
    rt.terrain_density=None;
}
fn current_terrain(rt:&mut Runtime,images:&mut Assets<Image>,s:&WeatherPresentation,patch:Option<TerrainFogPatch>)
    ->Option<(VolumeProfile,Vec3,RadialFrame)>{
    let Some(p)=patch.filter(|p|p.current(s))else{restore_terrain(rt,images);return None;};
    if !rt.terrain_density.is_some_and(|(revision,_)|revision==p.revision){
        if rt.high_original.is_none(){
            rt.high_original=Some(images.get(&rt.high_density)?.data.as_ref()?.clone());
        }
        let Some((spec,bytes))=density::resample_terrain(p.geometry,&p.heights,rt.high_original.as_ref()?)else{
            restore_terrain(rt,images);return None;
        };
        if let Some(mut high)=images.get_mut(&rt.high_density){high.data=Some(bytes);}
        else{restore_terrain(rt,images);return None;}
        rt.terrain_density=Some((p.revision,spec));
    }
    let (_,spec)=rt.terrain_density?;Some((spec,p.origin_world,p.frame))
}
fn update(
    mut commands: Commands,
    s: Res<WeatherPresentation>,
    terrain:Option<Res<TerrainFogInput>>,
    mut rt: ResMut<Runtime>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut stats: ResMut<WeatherFxStats>,
) {
    if !s.is_changed()&&!terrain.as_ref().is_some_and(|p|p.is_changed()) {
        return;
    }
    if !s.active() {
        restore_terrain(&mut rt,&mut images);
        clear_own(&mut commands, &mut rt, &mut stats);
        return;
    }
    let v = match s.validated() {
        Ok(v) => v,
        Err(detail) => {
            warn!("E176 off: {detail}");
            restore_terrain(&mut rt,&mut images);
            clear_own(&mut commands, &mut rt, &mut stats);
            return;
        }
    };
    rt.presented = true;
    let optic = s.optics();
    *stats = WeatherFxStats {
        effective_flash: optic.flash,
        ..default()
    };
    if s.geometry != rt.geometry {
        // The old optional source belongs to a different geometry; the
        // existing generator replaces the original bytes exactly once.
        rt.high_original=None;rt.terrain_density=None;
        // Replace data in existing handles; never leak per-frame textures.
        if let Some(mut map) = images.get_mut(&rt.low_density) {
            *map = density_image(s.geometry, WeatherQuality::GroundLow);
        }
        if let Some(mut map) = images.get_mut(&rt.high_density) {
            *map = density_image(s.geometry, WeatherQuality::VolumeHigh);
        }
        rt.geometry = s.geometry;
    }
    let patch=terrain.as_ref().and_then(|p|p.0);
    let terrain_volume=current_terrain(&mut rt,&mut images,&s,patch);
    if s.input.fog > 0.0001 {
        let (spec,fog_origin,fog_frame)=terrain_volume.unwrap_or((VolumeProfile::new(s.geometry,s.quality),s.input.origin_world,v.frame));
        let texture = if s.quality == WeatherQuality::GroundLow {
            rt.low_density.clone()
        } else {
            rt.high_density.clone()
        };
        let wind = v.wind_local.xz().normalize_or_zero();
        let phase = (v.time * 0.14).sin() as f32;
        // Small cyclic drift, guaranteed to leave zero-density texel margins intact.
        // An actual terrain-bound depression must not drift sideways across
        // its true height lattice. Historical spherical default keeps drift.
        let offset = if terrain_volume.is_some(){Vec3::ZERO}else{Vec3::new(wind.x, 0., wind.y) * phase * 0.025};
        let volume = FogVolume {
            fog_color: Color::srgb(0.80, 0.91, 1.0),
            density_factor: (if s.quality == WeatherQuality::GroundLow {
                0.064
            } else {
                0.075
            }) * s.input.fog,
            density_texture: Some(texture),
            density_texture_offset: offset,
            absorption: 0.06,
            scattering: 0.72,
            scattering_asymmetry: 0.10,
            light_tint: Color::srgb(0.86, 0.94, 1.),
            light_intensity: (if s.quality == WeatherQuality::GroundLow {
                5.4
            } else {
                6.8
            }) * (1. + 0.16 * optic.flash),
        };
        let rotation = Quat::from_mat3(&Mat3::from_cols(fog_frame.east, fog_frame.up, -fog_frame.north));
        let transform =
            Transform::from_translation(fog_origin + fog_frame.up * spec.center_y)
                .with_rotation(rotation)
                .with_scale(spec.scale);
        let e = rt
            .volume
            .unwrap_or_else(|| commands.spawn(Name::new("E176 native weather fog")).id());
        rt.volume = Some(e);
        // This is the owner-created independent root, not a child. Native
        // current scene/book gating may run after Transform propagation;
        // Bevy's fog extractor reads GlobalTransform directly, so publish
        // the exact same root transform now rather than lagging a rebase.
        commands.entity(e).insert((volume, transform, GlobalTransform::from(transform)));
        stats.fog_volumes = 1;
        stats.fog_steps = s.quality.ray_steps();
    } else if let Some(e) = rt.volume.take() {
        commands.entity(e).despawn();
    }
    // The CPU produces bounded native quads in two reused mesh assets, not an
    // entity-per-flake pool; precipitation is never a full-screen overlay.
    for (rain, e, handle, amount) in [
        (false, rt.snow, rt.snow_mesh.clone(), s.input.snow),
        (true, rt.rain, rt.rain_mesh.clone(), s.input.ice_rain),
    ] {
        if !s.precipitation || amount <= 0.0001 {
            commands.entity(e).insert(Visibility::Hidden);
            continue;
        }
        let (mesh, count, excluded) = particles::build(&s, v, rain);
        stats.excluded_shelter += excluded;
        if rain {
            stats.rain_quads = count
        } else {
            stats.snow_quads = count
        }
        if count == 0 {
            commands.entity(e).insert(Visibility::Hidden);
        } else if let Some(mut m) = meshes.get_mut(&handle) {
            *m = mesh;
            commands.entity(e).insert(Visibility::Visible);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn off_and_interior_neutral() {
        let mut s = WeatherPresentation::default();
        s.input.fog = 1.;
        s.input.snow = 1.;
        s.input.storm = 1.;
        s.input.thunder_flash = 1.;
        assert_eq!(s.optics(), WeatherOptics::default());
        assert!(s.fog_view().is_none());
        s.enabled = true;
        s.input.exterior = false;
        assert_eq!(s.optics(), WeatherOptics::default());
        assert!(s.fog_view().is_none());
        s.input.exterior = true;
        assert!((s.optics().sky_gain - (0.58 * 1.18)).abs() < 1e-6);
        s.reduce_flashes = true;
        assert_eq!(s.optics().flash, 0.);
        assert!((s.optics().sky_gain - 0.58).abs() < 1e-6);
    }
    #[test]
    fn validated_edges_and_caps() {
        let mut s = WeatherPresentation::default();
        for f in [WeatherQuality::GroundLow, WeatherQuality::VolumeHigh] {
            s.quality = f;
            assert!(f.ray_steps() <= 32);
            assert!(f.capacity().0 + f.capacity().1 <= 1550);
        }
        s.input.radial_up_world = Vec3::Z;
        s.input.east_hint_world = Vec3::X;
        assert!(s.validate().is_ok());
        s.input.east_hint_world = Vec3::Z;
        assert!(s.validate().is_err());
        s.input.east_hint_world = Vec3::X;
        s.input.snow = f32::NAN;
        assert!(s.validate().is_err());
        s.input.snow = 0.;
        s.input.shelters = vec![
            ShelterBox {
                center_local: Vec3::ZERO,
                half_extents: Vec3::ONE
            };
            9
        ];
        assert!(s.validate().is_err());
    }
    #[test]
    fn sphere_height_and_continuity() {
        let g = WeatherGeometry::default();
        assert_eq!(g.surface_y(0., 0.), 0.);
        let y = g.surface_y(50., 50.);
        assert!(
            (Vec3::new(50., g.planet_radius_m + y, 50.).length() - g.planet_radius_m).abs()
                < 0.0001
        );
        let mut s = WeatherPresentation {
            enabled: true,
            ..default()
        };
        s.input.storm = 0.8;
        let mut last = s.optics().sky_gain;
        for n in 0..=1000 {
            s.input.thunder_flash = n as f32 / 1000.;
            let x = s.optics().sky_gain;
            assert!((x - last).abs() < 0.0005);
            last = x;
        }
    }
}
