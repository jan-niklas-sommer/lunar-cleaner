//! E154 render material, masks and bounded cache.
//! Local owner and confirmed usage are provided by the adjacent runtime.
//! Bind once per actual visible authorized mesh; NEVER by generic color.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use std::collections::HashMap;

pub const WEAR: u8 = 1;
pub const SOOT: u8 = 2;
pub const FROST: u8 = 4;
pub const HOT: u8 = 8;
pub const WET: u8 = 16;
pub const HOT_UP: u8 = 32;
pub const SHARED_DUST: u8 = 64;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct WearExtension {
    #[uniform(100)]
    pub parameters: Vec4,
    #[texture(101)]
    #[sampler(102)]
    pub masks: Handle<Image>,
}
impl MaterialExtension for WearExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/e154_wear_surface.wesl".into()
    }
    // Defaults preserve the real standard shadow and prepass pipelines.
}
pub type WearMaterial = ExtendedMaterial<StandardMaterial, WearExtension>;

pub fn build_mask(bytes: &[u8]) -> Image {
    assert_eq!(bytes.len(), 1_398_100, "E154 full RGBA8 mip payload");
    let mut image = Image::new_uninit(
        Extent3d {
            width: 512,
            height: 512,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.data = Some(bytes.to_vec());
    image.texture_descriptor.mip_level_count = 10;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// The static class key uses quantized geometric parameters, not owner/entity
/// or a time-dependent value. Cache cardinality is bounded by original mesh
/// construction + material/LOD assets, not number of placed machines.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WearKey {
    flags: u8,
    scale_100: u16,
    lip_start_mm: i32,
    lip_width_mm: u16,
}
impl WearKey {
    pub fn new(flags: u8, repeat_per_m: f32, start_m: f32, width_m: f32) -> Self {
        Self {
            flags,
            scale_100: (100. * repeat_per_m).round().clamp(1., 65535.) as u16,
            lip_start_mm: (1000. * start_m).round() as i32,
            lip_width_mm: (1000. * width_m).round().clamp(0., 65535.) as u16,
        }
    }
    pub const fn flags(self) -> u8 {
        self.flags
    }
    fn parameters(self) -> Vec4 {
        Vec4::new(
            self.flags as f32,
            self.scale_100 as f32 / 100.,
            self.lip_start_mm as f32 / 1000.,
            if self.lip_width_mm == 0 {
                0.
            } else {
                1000. / self.lip_width_mm as f32
            },
        )
    }
}

#[derive(Resource, Default)]
pub struct WearCache {
    variants: HashMap<(AssetId<StandardMaterial>, WearKey), Handle<WearMaterial>>,
}
impl WearCache {
    pub fn get(
        &mut self,
        original: &Handle<StandardMaterial>,
        key: WearKey,
        source: &Assets<StandardMaterial>,
        wear: &mut Assets<WearMaterial>,
        mask: &Handle<Image>,
    ) -> Option<Handle<WearMaterial>> {
        let id = (original.id(), key);
        if let Some(h) = self.variants.get(&id) {
            return Some(h.clone());
        }
        let base = source.get(original)?;
        if base.alpha_mode != AlphaMode::Opaque || base.unlit {
            return None;
        }
        let mut base = base.clone();
        base.opaque_render_method = OpaqueRendererMethod::Forward;
        let h = wear.add(WearMaterial {
            base,
            extension: WearExtension {
                parameters: key.parameters(),
                masks: mask.clone(),
            },
        });
        self.variants.insert(id, h.clone());
        Some(h)
    }
    pub fn count(&self) -> usize {
        self.variants.len()
    }
}

/// CPU-owned semantic kind, resolved from the closest ModelSlot/owner marker.
/// An imported player's mesh nested in a vehicle is not a Vehicle owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceOwner<'a> {
    Tool(&'a str),
    Robot,
    Vehicle,
    Pipe,
    Station,
}
pub fn choose_key(
    owner: SurfaceOwner<'_>,
    material: &str,
    mesh: &str,
    min: Vec3,
    max: Vec3,
) -> Option<WearKey> {
    let k = |flags, repeat, lip, width| WearKey::new(flags, repeat, lip, width);
    match owner {
        SurfaceOwner::Station if mesh == "Hangar / RoofExterior" => {
            Some(k(FROST | WEAR, 0.65, 0., 0.))
        }
        SurfaceOwner::Vehicle
            if material.starts_with("Vehicle Exterior Paint ")
                && material.ends_with(" / FrostTop") =>
        {
            Some(k(FROST | WEAR | SHARED_DUST, 1.3, 0., 0.))
        }
        SurfaceOwner::Vehicle if material.starts_with("Vehicle Exterior Paint ") => {
            Some(k(WEAR | SHARED_DUST, 1.3, 0., 0.))
        }
        SurfaceOwner::Vehicle
            if matches!(
                material,
                "Vehicle Exterior Trim Grille" | "Vehicle Exterior Trim Hem"
            ) =>
        {
            Some(k(WEAR | SHARED_DUST, 1.3, 0., 0.))
        }
        SurfaceOwner::Pipe if material == "E154_CondensationOuter" => {
            Some(k(WET | WEAR, 2.4, 0., 0.))
        }
        SurfaceOwner::Tool(key)
            if key != "atem"
                && key != "feuerstock"
                && material.starts_with("E154_SootExterior_") =>
        {
            Some(k(SOOT | WEAR, 5.5, 0., 0.))
        }
        SurfaceOwner::Tool("bunsenbrenner") if mesh == "HeatGlyphTrim" && material == "steel" => {
            Some(k(HOT | SOOT | WEAR, 8.0, -min.z - 0.010, 0.010))
        }
        SurfaceOwner::Tool("bunsenbrenner")
            if mesh == "RetainingFerrule" && material == "Iceworks / Frostline enamel + steel" =>
        {
            Some(k(HOT | SOOT | WEAR, 8.0, -min.z - 0.012, 0.012))
        }
        SurfaceOwner::Tool(key)
            if key != "atem"
                && key != "feuerstock"
                && material == "E154_HeatFinish"
                && (mesh == "FrontTrim" || mesh.starts_with("ArtRail_") || mesh == "ArtCap") =>
        {
            if mesh == "ArtCap" {
                Some(k(HOT | HOT_UP | SOOT | WEAR, 7.0, max.y - 0.012, 0.012))
            } else {
                Some(k(HOT | SOOT | WEAR, 7.0, -min.z - 0.022, 0.022))
            }
        }
        SurfaceOwner::Robot if material.starts_with("E154_SootExterior_") => {
            Some(k(SOOT | WEAR, 4.0, 0., 0.))
        }
        // The robot's Module top collar is housing trim, not a terminal burner
        // lip. Only the real Heat module gets local use-dependent soot.
        // No guessed material class. No Cabin/Glass/Lens/Instrument/Status/
        // optical E151 tags; no generic legacy steel, rubber, painted body.
        _ => None,
    }
}

/// Four continuous local cosmetic values; only their packed quantized
/// presentation is attached to each authorized mesh instance (MeshTag).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WearState {
    pub frost: f32,
    pub heat: f32,
    pub soot: f32,
    pub wet: f32,
}
fn toward(current: f32, target: f32, dt: f32, seconds: f32) -> f32 {
    let step = (dt.max(0.) / seconds).clamp(0., 1.);
    if target > current {
        (current + step).min(target)
    } else {
        (current - step).max(target)
    }
}
impl WearState {
    pub fn exterior_cold() -> Self {
        Self {
            frost: 0.82,
            ..default()
        }
    }
    // Called only for an actually mounted tool and its validated active
    // flame/real shot state. Owner replacement/snapshot resets completely.
    pub fn tool_step(&mut self, active: bool, dt: f32) {
        self.heat = toward(
            self.heat,
            if active { 1. } else { 0. },
            dt,
            if active { 0.8 } else { 2.4 },
        );
        if active {
            self.soot = (self.soot + dt.max(0.) * 0.085).min(0.80);
        }
    }
    pub fn vehicle_step(&mut self, moving_or_working: bool, dt: f32) {
        self.frost = toward(
            self.frost,
            if moving_or_working { 0.08 } else { 0.82 },
            dt,
            if moving_or_working { 5. } else { 24. },
        );
    }
    pub fn pipe_step(&mut self, positive_flow: bool, dt: f32) {
        self.wet = toward(
            self.wet,
            if positive_flow { 0.90 } else { 0. },
            dt,
            if positive_flow { 1.5 } else { 4.5 },
        );
    }
    pub fn packed(self) -> u32 {
        let q = |x: f32| ((x.clamp(0., 1.) * 255.).round() as u32) & 255;
        q(self.frost) | (q(self.heat) << 8) | (q(self.soot) << 16) | (q(self.wet) << 24)
    }
    /// Only the channels explicitly authorized by this surface's static class
    /// are provided to the shader or GPU diagnostics. A warm tool body is not
    /// a hot nozzle; a cabin has no frost tag at all.
    pub fn packed_for(self, flags: u8) -> u32 {
        let mut allowed = self;
        if flags & FROST == 0 {
            allowed.frost = 0.;
        }
        if flags & HOT == 0 {
            allowed.heat = 0.;
        }
        if flags & SOOT == 0 {
            allowed.soot = 0.;
        }
        if flags & WET == 0 {
            allowed.wet = 0.;
        }
        allowed.packed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn semantic_mask_excludes_cabin_glass_optics_and_preview() {
        let z = Vec3::ZERO;
        assert!(
            choose_key(
                SurfaceOwner::Vehicle,
                "Vehicle Exterior Paint sage / FrostTop",
                "roof",
                z,
                z
            )
            .is_some()
        );
        assert!(
            choose_key(
                SurfaceOwner::Vehicle,
                "Vehicle Cabin Trim Seal",
                "seal",
                z,
                z
            )
            .is_none()
        );
        assert!(choose_key(SurfaceOwner::Vehicle, "glass", "window", z, z).is_none());
        assert!(
            choose_key(
                SurfaceOwner::Robot,
                "E154_HeatFinish",
                "Module top collar",
                z,
                Vec3::ONE
            )
            .is_none()
        );
        assert_eq!(
            choose_key(
                SurfaceOwner::Robot,
                "E154_SootExterior_tech",
                "Heat module",
                z,
                Vec3::ONE
            )
            .unwrap()
            .flags()
                & HOT,
            0
        );
        assert_eq!(
            choose_key(
                SurfaceOwner::Vehicle,
                "Vehicle Exterior Paint sage",
                "door inner edge",
                z,
                z
            )
            .unwrap()
            .flags
                & FROST,
            0
        );
        assert_eq!(
            choose_key(
                SurfaceOwner::Vehicle,
                "Vehicle Exterior Trim Hem",
                "hem",
                z,
                z
            )
            .unwrap()
            .flags
                & FROST,
            0
        );
        assert!(
            choose_key(
                SurfaceOwner::Vehicle,
                "Vehicle Exterior Trim Seal",
                "seal",
                z,
                z
            )
            .is_none()
        );
        assert!(
            choose_key(
                SurfaceOwner::Tool("plasmagewehr"),
                "E151_OpticalRing_Warm",
                "LightGlyphTrim",
                z,
                z
            )
            .is_none()
        );
        assert!(choose_key(SurfaceOwner::Station, "steel", "Hangar / Ceiling", z, z).is_none());
        assert!(
            choose_key(
                SurfaceOwner::Station,
                "steel",
                "Hangar / RoofExterior",
                z,
                z
            )
            .is_some()
        );
        assert!(
            choose_key(
                SurfaceOwner::Pipe,
                "E154_CondensationOuter",
                "Pipe barrel",
                z,
                z
            )
            .is_some()
        );
    }
    #[test]
    fn dynamic_state_is_local_bounded_and_returns_exactly_cold() {
        let mut a = WearState::default();
        let b = a;
        a.tool_step(true, 1.);
        assert_eq!(a.heat, 1.);
        assert_eq!(b.heat, 0.);
        a.tool_step(false, 2.4);
        assert_eq!(a.heat, 0.);
        assert_eq!((a.packed() >> 8) & 255, 0);
        a.pipe_step(true, 1.8);
        assert!(a.wet > 0.8);
        a.pipe_step(false, 4.5);
        assert_eq!(a.wet, 0.);
        let mut car = WearState::exterior_cold();
        car.vehicle_step(true, 5.);
        assert!(car.frost < 0.1);
        car.vehicle_step(false, 24.);
        assert!((car.frost - 0.82).abs() < 0.0001);
    }
    #[test]
    fn packing_clears_all_unauthorized_channels() {
        let all = WearState {
            frost: 1.,
            heat: 1.,
            soot: 1.,
            wet: 1.,
        };
        assert_eq!(all.packed_for(WEAR), 0);
        assert_eq!(all.packed_for(FROST | WEAR), 0x0000_00ff);
        assert_eq!(all.packed_for(HOT | SOOT | WEAR), 0x00ff_ff00);
        assert_eq!(all.packed_for(WET | WEAR), 0xff00_0000);
    }
    #[test]
    fn shared_material_cache_never_grows_with_owner_count() {
        let mut source = Assets::<StandardMaterial>::default();
        let mut variants = Assets::<WearMaterial>::default();
        let original = source.add(StandardMaterial {
            base_color: Color::srgb(0.3, 0.6, 0.5),
            metallic: 0.25,
            perceptual_roughness: 0.45,
            ..default()
        });
        let mast = source.add(StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        let masks = Handle::<Image>::default();
        let key = WearKey::new(FROST | WEAR, 1.3, 0., 0.);
        let key2 = WearKey::new(WEAR, 1.3, 0., 0.);
        let mut cache = WearCache::default();
        let first = cache
            .get(&original, key, &source, &mut variants, &masks)
            .unwrap();
        for _ in 0..1000 {
            assert_eq!(
                cache
                    .get(&original, key, &source, &mut variants, &masks)
                    .unwrap()
                    .id(),
                first.id()
            );
        }
        let second = cache
            .get(&original, key2, &source, &mut variants, &masks)
            .unwrap();
        assert_ne!(first.id(), second.id());
        assert!(
            cache
                .get(&mast, key, &source, &mut variants, &masks)
                .is_none()
        );
        assert_eq!(cache.count(), 2);
        let variant = variants.get(&first).unwrap();
        let base = source.get(&original).unwrap();
        assert_eq!(variant.base.base_color, base.base_color);
        assert_eq!(variant.base.perceptual_roughness, base.perceptual_roughness);
        assert_eq!(variant.base.metallic, base.metallic);
        assert_eq!(variant.extension.masks.id(), masks.id());
        assert_eq!(
            variant.base.opaque_render_method,
            OpaqueRendererMethod::Forward
        );
    }
}
