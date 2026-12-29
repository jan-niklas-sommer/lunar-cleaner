//! E254 optical-only water for the existing clipped spherical stream meshes.
//! One shared forward-blended material, no separate water geometry, camera,
//! simulation, or frosted-area changes. Explicit High reflection candidate
//! may reuse the existing camera's opaque-colour copy and depth prepass.
use bevy::{
    asset::AssetEventSystems,
    camera::{CameraMainTextureUsages, CameraUpdateSystems, Hdr, MainPassResolutionOverride, visibility::RenderLayers},
    core_pipeline::prepass::DepthPrepass,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin, ScreenSpaceTransmission, ScreenSpaceTransmissionQuality},
    prelude::*,
    render::{render_resource::{AsBindGroup, TextureFormat, TextureFormatFeatureFlags, TextureUsages, WgpuFeatures},
        renderer::{RenderAdapter, RenderDevice}, view::Msaa},
    shader::ShaderRef,
};
use crate::preview_streaming_mesh::SurfaceVertex;

/// These profiles control the optical detail only. High deliberately does
/// NOT advertise accepted SSR: the separately opted-in forward reflection
/// candidate still needs real shader, native visual and GPU-budget proof.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlobalWaterQuality {
    Low,
    #[default]
    Medium,
    High,
}
#[derive(Resource, Clone, Copy, Debug)]
pub struct GlobalWaterSettings {
    pub quality: GlobalWaterQuality,
    pub reduced_motion: bool,
    /// Linear scene-light colours from the existing E252 sky/light owner.
    /// Safe defaults remain usable when no probe/sky provider is connected.
    pub sky_horizon: Vec3,
    pub sky_zenith: Vec3,
}
impl Default for GlobalWaterSettings {
    fn default() -> Self {
        Self {
            quality: GlobalWaterQuality::Medium,
            reduced_motion: false,
            sky_horizon: Vec3::new(0.20, 0.39, 0.50),
            sky_zenith: Vec3::new(0.085, 0.24, 0.42),
        }
    }
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
struct WaterOptics {
    // Looping phase, ripple strength, second octave, tiny shoreline foam.
    #[uniform(100)]
    wave: Vec4,
    // xyz linear colour. horizon.w is the private explicit reflection gate.
    #[uniform(101)]
    horizon: Vec4,
    #[uniform(102)]
    zenith: Vec4,
}
impl MaterialExtension for WaterOptics {
    fn fragment_shader() -> ShaderRef {
        "forest_preview/global_water.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}
type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterOptics>;

#[derive(Resource, Clone)]
pub(super) struct WaterPalette(Handle<WaterMaterial>);

impl WaterPalette {
    // Replace the standard handle on exactly the existing water part. A
    // clipped, partly frozen lake must never acquire a second drawn plane.
    pub(super) fn apply(&self, entity: &mut EntityWorldMut) {
        entity
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(self.0.clone()),
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ));
    }
}

/// The already-rendered wave phase, shared only with the optical lake bed.
/// No extra simulation clock, authority, geometry or water-level source.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct WaterBedRead(pub Vec4);
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WaterOpticsReady;

#[derive(Default)]
pub struct GlobalWaterPlugin;
impl Plugin for GlobalWaterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GlobalWaterSettings>()
            .init_resource::<WaterBedRead>()
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .add_systems(Startup, setup_water)
            .add_systems(Update, animate_water.in_set(WaterOpticsReady));
        if std::env::var_os("FOREST_WATER_REFLECTION_CANDIDATE").as_deref() == Some(std::ffi::OsStr::new("1")) {
            // Before actual asset event extraction, after the camera's physical
            // target dimensions update. If E252 removes its borrowed depth
            // later in Last, WESL's final extracted layout falls back safely.
            app.init_resource::<ReflectionCandidate>().add_systems(PostUpdate,
                sync_reflection_candidate.after(CameraUpdateSystems).before(AssetEventSystems));
        }
    }
}
// The original blended material stays entirely unchanged unless this explicit
// candidate can reuse a real current HDR camera/depth prepass. Bevy's own
// transmissive phase supplies one opaque-colour copy, not a second render.
const REFLECTION_SENTINEL: f32 = 0.0001;
const MAX_REFLECTION_PIXELS: u64 = 4_194_304; // at most 32 MiB RGBA16F copy
#[derive(Resource, Default)]
struct ReflectionCandidate {
    device_ticks: Option<(u32, u32)>,
    max_target: Option<u32>,
    // True only when this candidate introduced the transmission component.
    active: Option<(Entity, bool)>,
}
impl ReflectionCandidate {
    fn recheck_device(&mut self, world: &World) {
        let (Some(device), Some(adapter)) = (world.get_resource_ref::<RenderDevice>(),
            world.get_resource_ref::<RenderAdapter>()) else {
            self.device_ticks = None; self.max_target = None; return;
        };
        let ticks = (device.last_changed().get(), adapter.last_changed().get());
        if self.device_ticks == Some(ticks) { return; }
        self.device_ticks = Some(ticks);
        let features = device.features();
        let usable = |format: TextureFormat| if features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
            adapter.get_texture_format_features(format)
        } else { format.guaranteed_format_features(features) };
        let colour = usable(TextureFormat::Rgba16Float);
        let depth = usable(TextureFormat::Depth32Float);
        let colour_usages = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC |
            TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
        let depth_usages = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
        self.max_target = (!cfg!(target_arch = "wasm32") &&
            colour.allowed_usages.contains(colour_usages) &&
            colour.flags.contains(TextureFormatFeatureFlags::FILTERABLE) &&
            depth.allowed_usages.contains(depth_usages))
            .then(|| device.limits().max_texture_dimension_2d);
        if self.max_target.is_none() { warn!("E254_REFLECTION_CANDIDATE_REFUSED: unsupported HDR colour/depth formats"); }
    }
}
fn selected_reflection_camera(world: &mut World, max_target: u32) -> Option<(Entity, bool)> {
    let mut cameras = world.query_filtered::<(Entity, &Camera, &Projection, Has<Hdr>,
        Has<DepthPrepass>, Has<MainPassResolutionOverride>, Option<&Msaa>, Option<&RenderLayers>,
        Option<&ScreenSpaceTransmission>, &CameraMainTextureUsages), With<Camera3d>>();
    let mut active = cameras.iter(world).filter(|(_, c, ..)| c.is_active);
    let (entity, camera, projection, hdr, depth, resolution_override, msaa, layers, transmission, usage) = active.next()?;
    // Only the existing single world view. In particular, never allocate
    // another prepass, change AA or reflect a fieldbook-only layer mask.
    if active.next().is_some() || !hdr || !depth || resolution_override ||
        !matches!(projection, Projection::Perspective(_)) ||
        !msaa.is_some_and(|m| *m == Msaa::Off) ||
        !usage.0.contains(TextureUsages::COPY_SRC) ||
        layers.is_some_and(|l| !l.intersects(&RenderLayers::default())) ||
        transmission.is_some_and(|t| t.steps != 1) { return None; }
    let target = camera.physical_target_size()?;
    let viewport = camera.physical_viewport_size()?;
    if target.min_element() < 16 || viewport.min_element() < 16 ||
        target.max_element() > max_target ||
        u64::from(target.x) * u64::from(target.y) > MAX_REFLECTION_PIXELS ||
        viewport.x > target.x || viewport.y > target.y { return None; }
    if camera.viewport.as_ref().is_some_and(|v|
        v.physical_position.x > target.x - viewport.x ||
        v.physical_position.y > target.y - viewport.y) { return None; }
    Some((entity, transmission.is_some()))
}
fn set_reflection_material(world: &mut World, enabled: bool) -> bool {
    let Some(handle) = world.get_resource::<WaterPalette>().map(|p| p.0.clone()) else { return false; };
    let Some(mut materials) = world.get_resource_mut::<Assets<WaterMaterial>>() else { return false; };
    let Some(previous) = materials.get(&handle) else { return false; };
    let flag = if enabled { 1. } else { 0. };
    let sentinel = if enabled { REFLECTION_SENTINEL } else { 0. };
    if previous.extension.horizon.w != flag || previous.base.specular_transmission != sentinel {
        let Some(mut material) = materials.get_mut(&handle) else { return false; };
        // Bevy ExtendedMaterial delegates reads_view_transmission_texture to
        // StandardMaterial. A positive sentinel selects Transmissive *before*
        // Blend, but this custom shader sets its own PBR transmission to zero.
        material.base.specular_transmission = sentinel;
        material.extension.horizon.w = flag;
    }
    true
}
fn release_reflection(world: &mut World, state: &mut ReflectionCandidate) {
    // Restore the original shared material even if the camera disappeared.
    set_reflection_material(world, false);
    if let Some((entity, introduced)) = state.active.take() {
        // Never remove a pre-existing component or one subsequently changed
        // by another camera owner.
        if introduced && world.get::<ScreenSpaceTransmission>(entity)
            .is_some_and(|t| t.steps == 1 && t.quality == ScreenSpaceTransmissionQuality::Low) {
            world.entity_mut(entity).remove::<ScreenSpaceTransmission>();
        }
        info!("E254_REFLECTION_CANDIDATE_OFF");
    }
}
fn sync_reflection_candidate(world: &mut World) {
    world.resource_scope(|world, mut state: Mut<ReflectionCandidate>| {
        state.recheck_device(world);
        let high = world.get_resource::<GlobalWaterSettings>().is_some_and(|s| s.quality == GlobalWaterQuality::High);
        let selected = state.max_target.filter(|_| high).and_then(|limit| selected_reflection_camera(world, limit));
        let Some((entity, has_transmission)) = selected else { release_reflection(world, &mut state); return; };
        if state.active.is_some_and(|(previous, _)| previous != entity) { release_reflection(world, &mut state); }
        if !set_reflection_material(world, true) { release_reflection(world, &mut state); return; }
        let previously_owned = state.active.is_some_and(|(_, introduced)| introduced);
        if !has_transmission {
            world.entity_mut(entity).insert(ScreenSpaceTransmission {
                steps: 1, quality: ScreenSpaceTransmissionQuality::Low,
            });
        }
        if state.active.is_none() { info!("E254_REFLECTION_CANDIDATE_ON: one current HDR view, unverified"); }
        state.active = Some((entity, previously_owned || !has_transmission));
    });
}
fn finite_sky(colour: Vec3, fallback: Vec3) -> Vec4 {
    let colour = if colour.is_finite() {
        colour.clamp(Vec3::ZERO, Vec3::splat(1.75))
    } else {
        fallback
    };
    colour.extend(0.)
}
fn optics(settings: &GlobalWaterSettings, phase: f32) -> WaterOptics {
    let (amplitude, fine, foam) = match settings.quality {
        GlobalWaterQuality::Low => (0.48, 0., 0.45),
        GlobalWaterQuality::Medium => (0.82, 0.65, 0.8),
        GlobalWaterQuality::High => (1., 1., 1.),
    };
    let default = GlobalWaterSettings::default();
    WaterOptics {
        wave: Vec4::new(phase, amplitude, fine, foam),
        horizon: finite_sky(settings.sky_horizon, default.sky_horizon),
        zenith: finite_sky(settings.sky_zenith, default.sky_zenith),
    }
}
fn setup_water(
    mut commands: Commands,
    settings: Res<GlobalWaterSettings>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    commands.insert_resource(WaterPalette(materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            metallic: 0.,
            perceptual_roughness: 0.30,
            reflectance: 0.42,
            ..default()
        },
        extension: optics(&settings, 0.),
    })));
}
fn animate_water(
    time: Res<Time>,
    mut phase: Local<f32>,
    mut bed: ResMut<WaterBedRead>,
    settings: Res<GlobalWaterSettings>,
    palette: Res<WaterPalette>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    // Both wave harmonics use integer multiples of the phase, so wrapping
    // by TAU doesn't create a temporal pop. Reduced motion freezes it.
    if !settings.reduced_motion {
        *phase = (*phase + time.delta_secs().clamp(0., 0.10) * 1.15)
            .rem_euclid(std::f32::consts::TAU);
    }
    let mut next = optics(&settings, *phase);
    let strength = match settings.quality {
        GlobalWaterQuality::Low => 0.,
        GlobalWaterQuality::Medium => 0.14,
        GlobalWaterQuality::High => 0.24,
    };
    // Bed modulation is non-emissive and remains subject to existing
    // PBR illumination; Low makes the ground path free of waves.
    let next_bed = if strength > 0. { Vec4::new(*phase, strength, 0., 0.) } else { Vec4::ZERO };
    let Some(previous) = materials.get(&palette.0) else {
        return;
    };
    // The post-camera candidate owner exclusively controls this explicit flag.
    // Normal Low/Medium/default always retain the original zero.
    next.horizon.w = previous.extension.horizon.w;
    if bed.0 != next_bed { bed.0 = next_bed; }
    if previous.extension.wave != next.wave
        || previous.extension.horizon != next.horizon
        || previous.extension.zenith != next.zenith
    {
        if let Some(mut material) = materials.get_mut(&palette.0) {
            material.extension = next;
        }
    }
}

/// Encode only optical attributes, from the exact already clipped water
/// vertices. Body metres are stable across neighbour LODs and camera rebases;
/// actual bed elevation provides depth even at newly clipped shore crossings.
/// The existing earth pigment may overwrite vertex colour; the water shader
/// deliberately uses UVs, not that older tint, so the two adapters coexist.
pub(super) fn prepare_mesh(
    mesh: &mut Mesh,
    vertices: &[SurfaceVertex],
    level_m: f64,
) -> Result<(), &'static str> {
    if !level_m.is_finite() || mesh.count_vertices() != vertices.len() {
        return Err("invalid clipped water optical mesh");
    }
    let mut uv0 = Vec::with_capacity(vertices.len());
    let mut uv1 = Vec::with_capacity(vertices.len());
    for vertex in vertices {
        let p = vertex.body_position.as_vec3();
        let depth = (level_m - vertex.support_elevation_m).max(0.) as f32;
        if !p.is_finite() || p.length_squared() <= 0. || !depth.is_finite() {
            return Err("invalid clipped water optical vertex");
        }
        uv0.push([p.x, p.y]);
        uv1.push([p.z, depth]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv0);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv1);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; vertices.len()]);
    Ok(())
}
