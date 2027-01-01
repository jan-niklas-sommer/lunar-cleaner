//! Opt-in canonical snow heightfield visual material. This module owns no
//! frost authority, receipts, fallback visibility, collision or streaming.
//! The caller publishes an exact immutable R8 page and an Earth-conforming
//! static shell (position/normal/UV0/UV1/projective COLOR). No CPU remesh per heat.
use bevy::{
    camera::primitives::Aabb,
    material::OpaqueRendererMethod,
    math::Vec3A,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

pub const HEIGHTFIELD_SHADER: &str = "forest_preview/global_snow_heightfield.wesl";
/// Prevent coplanar depth fighting even when a tiny positive cell lies in an
/// otherwise zero-height mesh triangle. Exact zero fragments never write depth.
/// The shell must follow the actual Earth triangles, not a second terrain LOD.
pub const SHELL_BIAS_M: f32 = 0.003;
const MAX_TEXTURE_SIDE: u32 = 8192;
const MAX_MASK_BYTES: u64 = 24 * 1024 * 1024;
const MAX_THICKNESS_M: f32 = 1.0;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct SnowHeightfieldExtension {
    // xy=core dimensions excluding one exact gutter, z=staging visibility.
    #[uniform(100)]
    core_and_visible: UVec4,
    // Canonical boundary ownership, UMin UMax VMin VMax.
    #[uniform(101)]
    edge_owner: UVec4,
    // Exact row/column coordinates at the four canonical corners, including
    // gutters; UMinVMin, UMaxVMin, UMinVMax, UMaxVMax.
    #[uniform(102)]
    corners_low: UVec4,
    #[uniform(103)]
    corners_high: UVec4,
    // xyz=planet center in static mesh local coordinates; w=nominal thickness.
    #[uniform(104)]
    center_and_depth: Vec4,
    #[texture(105)]
    mask: Handle<Image>,
    #[texture(106)]
    #[sampler(107)]
    snow_color: Handle<Image>,
    #[texture(108)]
    #[sampler(109)]
    snow_normal: Handle<Image>,
    #[texture(110)]
    #[sampler(111)]
    snow_orm: Handle<Image>,
    #[uniform(112)]
    body_from_local: Mat3,
    #[uniform(113)]
    origin_body: Vec4,
    // COLOR is projective chart data, not pigment. Restore the original
    // material tint after StandardMaterial's vertex-color multiplication.
    #[uniform(114)]
    snow_tint: Vec4,
}

impl MaterialExtension for SnowHeightfieldExtension {
    fn vertex_shader() -> ShaderRef {
        HEIGHTFIELD_SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        HEIGHTFIELD_SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        HEIGHTFIELD_SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        HEIGHTFIELD_SHADER.into()
    }
    // Force alpha-mask scheduling (depth/shadow fragment runs even with no
    // color attachment). Actual visibility uses an integer frost byte, not
    // interpolated alpha, and survivors are fully opaque.
    fn alpha_mode() -> Option<AlphaMode> {
        Some(AlphaMode::Mask(0.5))
    }
    fn enable_oit() -> bool {
        false
    }
}

pub type SnowHeightfieldMaterial = ExtendedMaterial<StandardMaterial, SnowHeightfieldExtension>;
pub struct SnowHeightfieldPlugin;
impl Plugin for SnowHeightfieldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<SnowHeightfieldMaterial>::default());
    }
}

fn valid_core(core: UVec2) -> bool {
    core.min_element() > 0
        && core.max_element() <= MAX_TEXTURE_SIDE - 2
        && (u64::from(core.x) + 2) * (u64::from(core.y) + 2) <= MAX_MASK_BYTES
}
fn valid_depth(depth: f32) -> bool {
    depth.is_finite() && depth > 0. && depth <= MAX_THICKNESS_M
}
/// The image is a direct, not sRGB, canonical byte R8 texture. The supplied
/// dimensions exclude one exact gutter on each side. Never use a filtered or
/// mip-substituted coverage bit; shaders use textureLoad and round to u8.
pub fn exact_heightfield_image(image: &Image, core: UVec2) -> bool {
    valid_core(core)
        && image.texture_descriptor.format == TextureFormat::R8Unorm
        && image.texture_descriptor.dimension == TextureDimension::D2
        && image.texture_descriptor.size.width == core.x + 2
        && image.texture_descriptor.size.height == core.y + 2
        && image.texture_descriptor.size.depth_or_array_layers == 1
        && image.texture_descriptor.mip_level_count == 1
        && image.texture_descriptor.sample_count == 1
        && image
            .data
            .as_ref()
            .is_some_and(|d| d.len() == (core.x as usize + 2) * (core.y as usize + 2))
}
fn corner_pair(a: UVec2, b: UVec2) -> UVec4 {
    UVec4::new(a.x, a.y, b.x, b.y)
}

/// Construct two independent handles (staging=false / active=true) with
/// identical layout and pipeline key. The owner must observe actual prepared
/// material/image/pipeline evidence before switching visibility atomically.
/// The old Earth must remain the collision/render support under the shell.
#[allow(clippy::too_many_arguments)]
pub fn snow_heightfield_material(
    mask: Handle<Image>,
    core_size: UVec2,
    edge_owns_boundary: [bool; 4],
    corner_texels: [UVec2; 4],
    planet_center_local: Vec3,
    thickness_m: f32,
    mut base: StandardMaterial,
    snow_maps: [Handle<Image>; 3],
    body_from_local: Mat3,
    origin_body: Vec3,
    pilot_visible: bool,
) -> Option<SnowHeightfieldMaterial> {
    if !valid_core(core_size)
        || !valid_depth(thickness_m)
        || !planet_center_local.is_finite()
        || !origin_body.is_finite()
        || !body_from_local.is_finite()
        || corner_texels
            .iter()
            .any(|c| c.x > core_size.x + 1 || c.y > core_size.y + 1)
    {
        return None;
    }
    // A real local/body rotation and unit-scale mesh are required. The shader
    // uses the authored normal in local coordinates; no per-camera frame offset.
    let axes = [
        body_from_local.x_axis,
        body_from_local.y_axis,
        body_from_local.z_axis,
    ];
    if axes.iter().any(|a| (a.length_squared() - 1.).abs() > 1e-3)
        || axes[0].dot(axes[1]).abs() > 1e-3
        || axes[0].dot(axes[2]).abs() > 1e-3
        || axes[1].dot(axes[2]).abs() > 1e-3
        || (body_from_local.determinant() - 1.).abs() > 1e-3
    {
        return None;
    }
    let tint = base.base_color.to_linear();
    let snow_tint = Vec4::new(tint.red, tint.green, tint.blue, 1.);
    if !snow_tint.is_finite() {
        return None;
    }
    // This is a separate forward snow shell, never deferred/transparent. The
    // supplied original triplanar textures are the only snow-detail textures;
    // UV0 remains solely for frost-page sampling, not material atlas UVs.
    base.alpha_mode = AlphaMode::Mask(0.5);
    base.opaque_render_method = OpaqueRendererMethod::Forward;
    base.base_color = Color::WHITE;
    base.base_color_texture = None;
    base.normal_map_texture = None;
    base.metallic_roughness_texture = None;
    base.occlusion_texture = None;
    base.metallic = 0.;
    base.unlit = false;
    let [snow_color, snow_normal, snow_orm] = snow_maps;
    Some(ExtendedMaterial {
        base,
        extension: SnowHeightfieldExtension {
            core_and_visible: UVec4::new(core_size.x, core_size.y, u32::from(pilot_visible), 0),
            edge_owner: UVec4::from_array(edge_owns_boundary.map(u32::from)),
            corners_low: corner_pair(corner_texels[0], corner_texels[1]),
            corners_high: corner_pair(corner_texels[2], corner_texels[3]),
            center_and_depth: planet_center_local.extend(thickness_m),
            mask,
            snow_color,
            snow_normal,
            snow_orm,
            body_from_local,
            origin_body: origin_body.extend(0.),
            snow_tint,
        },
    })
}

/// Conservatively enlarge the actual *local* mesh AABB by the maximum normal
/// displacement in each dimension. Never enlarge the Earth/collision bounds.
pub fn padded_snow_aabb(aabb: Aabb, thickness_m: f32) -> Option<Aabb> {
    if !valid_depth(thickness_m)
        || !aabb.center.is_finite()
        || !aabb.half_extents.is_finite()
        || aabb.half_extents.min_element() < 0.
    {
        return None;
    }
    let half_extents = aabb.half_extents + Vec3A::splat(thickness_m + SHELL_BIAS_M);
    half_extents.is_finite().then_some(Aabb {
        center: aabb.center,
        half_extents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, render::render_resource::Extent3d};
    fn image(core: UVec2, format: TextureFormat) -> Image {
        Image::new_fill(
            Extent3d {
                width: core.x + 2,
                height: core.y + 2,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[0],
            format,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
    }
    #[test]
    fn exact_r8_gutter_shape_and_non_square_page() {
        let core = UVec2::new(17, 29);
        let mut data = image(core, TextureFormat::R8Unorm);
        assert!(exact_heightfield_image(&data, core));
        assert!(!exact_heightfield_image(&data, UVec2::new(29, 17)));
        data.texture_descriptor.format = TextureFormat::R8Uint;
        assert!(!exact_heightfield_image(&data, core));
        data.texture_descriptor.format = TextureFormat::R8Unorm;
        data.texture_descriptor.mip_level_count = 2;
        assert!(!exact_heightfield_image(&data, core));
        assert!(!valid_core(UVec2::ZERO));
        assert!(valid_core(UVec2::new(8190, 2046)));
        assert!(!valid_core(UVec2::new(8190, 4096)));
        assert!(!valid_core(UVec2::new(8191, 1)));
    }
    #[test]
    fn aabb_covers_every_normal_displacement_and_rejects_bad_depth() {
        let bounds = Aabb::from_min_max(Vec3::splat(-5.), Vec3::splat(7.));
        let enlarged = padded_snow_aabb(bounds, 0.15).unwrap();
        assert_eq!(enlarged.center, bounds.center);
        assert!(
            enlarged.half_extents.min_element()
                >= bounds.half_extents.max_element() + 0.15 + SHELL_BIAS_M - 1e-6
        );
        for depth in [0., -0.1, f32::NAN, f32::INFINITY, 1.01] {
            assert!(padded_snow_aabb(bounds, depth).is_none());
        }
    }
    #[test]
    fn staging_and_active_are_two_exact_uniform_states() {
        let create = |visible| {
            snow_heightfield_material(
                Handle::default(),
                UVec2::new(3, 5),
                [true, false, true, false],
                [
                    UVec2::new(1, 1),
                    UVec2::new(4, 1),
                    UVec2::new(1, 6),
                    UVec2::new(4, 6),
                ],
                Vec3::new(0., -2000., 0.),
                0.15,
                StandardMaterial::default(),
                [Handle::default(), Handle::default(), Handle::default()],
                Mat3::IDENTITY,
                Vec3::Y * 2000.,
                visible,
            )
            .unwrap()
        };
        let a = create(false);
        let b = create(true);
        assert_eq!(a.extension.core_and_visible, UVec4::new(3, 5, 0, 0));
        assert_eq!(b.extension.core_and_visible, UVec4::new(3, 5, 1, 0));
        assert_eq!(a.extension.edge_owner, b.extension.edge_owner);
        assert_eq!(a.extension.corners_high, b.extension.corners_high);
        assert_eq!(a.extension.center_and_depth, b.extension.center_and_depth);
        assert!(matches!(a.base.alpha_mode, AlphaMode::Mask(0.5)));
        assert!(matches!(b.base.alpha_mode, AlphaMode::Mask(0.5)));
        assert!(matches!(
            a.base.opaque_render_method,
            OpaqueRendererMethod::Forward
        ));
    }
    #[test]
    fn exact_byte_roundtrip_and_non_alpha_height_floor() {
        // Independent scalar oracle for the shader byte roundtrip and its
        // geometry-only minimum. Small positive bytes remain opaque; a zero
        // fragment is invisible irrespective of interpolated vertex height.
        for byte in 0u8..=255 {
            let raw = f32::from(byte) / 255.;
            let restored = (raw * 255.).round() as u8;
            assert_eq!(restored, byte);
            let depth = (0.15 * raw).max(SHELL_BIAS_M);
            assert!(depth >= SHELL_BIAS_M && depth <= 0.15);
            assert_eq!(restored > 0, byte > 0);
        }
        assert_eq!(0.15f32.max(SHELL_BIAS_M), 0.15);
        // True projective chart is a homogeneous ratio, not a linear UV.
        // Two points at unequal denominator values, actual barycentric mix.
        let a = Vec3::new(0., 0.4 * 0.8, 0.8);
        let b = Vec3::new(1.2, 0.4 * 1.2, 1.2);
        let mixed = a.lerp(b, 0.5);
        assert!((mixed.x / mixed.z - 0.6).abs() < 1e-6);
        assert!((mixed.y / mixed.z - 0.4).abs() < 1e-6);
    }
    #[test]
    fn all_passes_share_one_exact_guard_no_transparent_mode() {
        let shader = include_str!("../../assets/forest_preview/global_snow_heightfield.wesl");
        assert!(matches!(
            SnowHeightfieldExtension::alpha_mode(),
            Some(AlphaMode::Mask(0.5))
        ));
        assert!(
            SnowHeightfieldExtension::enable_prepass()
                && SnowHeightfieldExtension::enable_shadows()
        );
        assert!(!SnowHeightfieldExtension::enable_oit());
        assert_eq!(
            shader.matches("require_visible_frost(in.color);").count(),
            3
        );
        assert!(shader.contains("round(textureLoad(mask, texel, 0).r * 255.0)"));
        assert!(shader.contains("core_and_visible.z == 0u"));
        assert!(shader.contains("const SHELL_BIAS_M: f32 = 0.003;"));
    }
}
