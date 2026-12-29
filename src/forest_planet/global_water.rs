//! E254 optical-only water for the existing clipped spherical stream meshes.
//! One shared forward-blended material, no separate water geometry, camera,
//! reflection target, simulation, or frosted-area changes. Opt-in only.
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use crate::preview_streaming_mesh::SurfaceVertex;

/// These profiles control the optical detail only. High deliberately does
/// NOT advertise SSR: transparent forward water needs a separately measured
/// supported reflection path, not just a deferred camera SSR component.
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
    // xyz linear colour. The additional component is reserved for alignment.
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
    }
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
    let next = optics(&settings, *phase);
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
