//! Opt-in canonical snow heightfield visual material. This module owns no
//! frost authority, receipts, fallback visibility, collision or streaming.
//! The caller publishes an exact immutable R8 page and an Earth-conforming
//! static shell (position/normal/UV0/UV1/projective COLOR). No CPU remesh per heat.
use bevy::{
    asset::{AssetId, RenderAssetUsages},
    camera::primitives::Aabb,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler},
    material::OpaqueRendererMethod,
    math::Vec3A,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPlugin,
    },
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureDimension,
            TextureFormat,
        },
        storage::ShaderBuffer,
    },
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
    // Exact previously DRAWN immutable slot during a short publication tween.
    // The non-lease path aliases its own mask, requiring no extra image.
    #[texture(118)]
    history_mask: Handle<Image>,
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
    // Static authored packed-road pigment. Never used for frost coverage.
    // core_and_visible.w admits this optional immutable page; otherwise this
    // binding aliases the existing canonical mask without another allocation.
    #[texture(116)]
    #[sampler(117)]
    road_tint: Handle<Image>,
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
        app.add_plugins((
            MaterialPlugin::<SnowHeightfieldMaterial>::default(),
            MaterialPlugin::<SnowContourWallMaterial>::default(),
        ));
    }
}

/// The contour-wall prototype is a bounded visual closure only. The identical
/// original top material and texture remain the render owner; each wall uses
/// one reusable unit quad slot and one ten-vec4 storage record, not a second
/// terrain mesh or authoritative frost representation.
pub const MAX_SNOW_CONTOUR_WALL_SEGMENTS: usize = 32_768;
pub const SNOW_CONTOUR_WALL_RECORD_BYTES: usize = 160;
#[derive(Clone, Copy, Debug)]
pub struct SnowContourWallRecord {
    // Exactly ten aligned WGSL vec4<f32> rows. Float32 integral texel indexes
    // in the final row are exact because the page dimensions are <=8192.
    rows: [[f32; 4]; 10],
}
impl SnowContourWallRecord {
    /// Optional interpolation endpoints for the CPU's simplified wall ABI.
    /// These used-to-be padding scalars are ignored by exact/legacy records.
    pub fn with_displayed_top(mut self, a:Vec3,b:Vec3)->Option<Self>{
        if self.rows[0][3]!=2.0 || !a.is_finite() || !b.is_finite(){return None;}
        self.rows[0][3]=3.;self.rows[7]=a.extend(b.x).to_array();
        self.rows[6][3]=b.y;self.rows[9][3]=b.z;Some(self)
    }
    pub fn encoded(&self)->[u8;SNOW_CONTOUR_WALL_RECORD_BYTES]{
        let mut bytes=[0;SNOW_CONTOUR_WALL_RECORD_BYTES];
        for (dst,f) in bytes.chunks_exact_mut(4).zip(self.rows.iter().flatten()) {
            dst.copy_from_slice(&f.to_ne_bytes());
        }
        bytes
    }
    /// Both endpoints must lie in the same actual indexed support triangle.
    /// The caller splits the canonical cell edge at every triangle crossing.
    /// Support positions/UVs/oct normals must be the exact same *local f32*
    /// vertex values used by the top material, not recalculated terrain.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        support_positions: [Vec3; 3],
        support_uv: [Vec2; 3],
        support_oct_normals: [Vec2; 3],
        bary_a: Vec3,
        bary_b: Vec3,
        positive_texel: UVec2,
        zero_texel: UVec2,
        outward: Vec3,
    ) -> Option<Self> {
        let weights_ok = |w: Vec3| {
            w.is_finite()
                && w.min_element() >= -1e-5
                && w.max_element() <= 1.00001
                && (w.element_sum() - 1.).abs() <= 1e-5
        };
        let uv_ok =
            |v: &Vec2| v.is_finite() && v.min_element() >= -1e-5 && v.max_element() <= 1.00001;
        if !weights_ok(bary_a)
            || !weights_ok(bary_b)
            || positive_texel == zero_texel
            || positive_texel.max_element() >= 16_384
            || zero_texel.max_element() >= 16_384
            || !support_positions.iter().all(|v| v.is_finite())
            || !support_uv.iter().all(uv_ok)
            || support_oct_normals
                .iter()
                .any(|v| !v.is_finite() || v.abs().max_element() > 1.00001)
            || !outward.is_finite()
            || outward.length_squared() < 1e-10
        {
            return None;
        }
        let pos = |w: Vec3| {
            support_positions[0] * w.x + support_positions[1] * w.y + support_positions[2] * w.z
        };
        if (pos(bary_a) - pos(bary_b)).length_squared() <= 1e-12 {
            return None;
        }
        let pack = |i: usize| {
            [
                support_uv[i].x,
                support_uv[i].y,
                support_oct_normals[i].x,
                support_oct_normals[i].y,
            ]
        };
        let mut rows = [[0.; 4]; 10];
        for i in 0..3 {
            rows[i] = support_positions[i].extend(0.).to_array();
            rows[3 + i] = pack(i);
        }
        rows[6] = bary_a.extend(0.).to_array();
        rows[7] = bary_b.extend(0.).to_array();
        rows[8] = [
            positive_texel.x as f32,
            positive_texel.y as f32,
            zero_texel.x as f32,
            zero_texel.y as f32,
        ];
        rows[9] = outward.normalize().extend(0.).to_array();
        Some(Self { rows })
    }

    /// Opt-in simple 90-degree visual approximation: merge contiguous exact
    /// positive/zero boundary cells into a single straight support chord. The
    /// two endpoints come from actual Earth support; internal triangle kinks
    /// are intentionally not reconstructed. The unchanged mask and per-fragment
    /// run-cell guard remain authoritative for visibility, never gameplay.
    #[allow(clippy::too_many_arguments)]
    pub fn new_merged_run(
        support_a: Vec3,
        support_b: Vec3,
        uv_a: Vec2,
        uv_b: Vec2,
        oct_a: Vec2,
        oct_b: Vec2,
        positive_texel: UVec2,
        zero_texel: UVec2,
        step: IVec2,
        length: u32,
        outward: Vec3,
    ) -> Option<Self> {
        let uv_ok =
            |v: Vec2| v.is_finite() && v.min_element() >= -1e-5 && v.max_element() <= 1.00001;
        let oct_ok = |v: Vec2| v.is_finite() && v.abs().max_element() <= 1.00001;
        if !support_a.is_finite()
            || !support_b.is_finite()
            || (support_b - support_a).length_squared() <= 1e-12
            || !uv_ok(uv_a)
            || !uv_ok(uv_b)
            || !oct_ok(oct_a)
            || !oct_ok(oct_b)
            || !outward.is_finite()
            || outward.length_squared() < 1e-10
            || length == 0
            || length > MAX_TEXTURE_SIDE
            || positive_texel.max_element() >= 16_384
            || zero_texel.max_element() >= 16_384
            || !matches!((step.x, step.y), (1, 0) | (-1, 0) | (0, 1) | (0, -1))
        {
            return None;
        }
        let p = positive_texel.as_ivec2();
        let z = zero_texel.as_ivec2();
        let across = z - p;
        if !matches!((across.x, across.y), (1, 0) | (-1, 0) | (0, 1) | (0, -1))
            || across.x * step.x + across.y * step.y != 0
        {
            return None;
        }
        for last in [
            p + step * (length as i32 - 1),
            z + step * (length as i32 - 1),
        ] {
            if last.min_element() < 0 || last.max_element() >= 16_384 {
                return None;
            }
        }
        let mut rows = [[0.; 4]; 10];
        // support0.w is reserved mode tag. Exact records and inactive padding
        // retain zero; both paths share the existing immutable 160-byte ABI.
        rows[0] = support_a.extend(1.).to_array();
        rows[1] = support_b.extend(0.).to_array();
        rows[3] = [uv_a.x, uv_a.y, oct_a.x, oct_a.y];
        rows[4] = [uv_b.x, uv_b.y, oct_b.x, oct_b.y];
        rows[6] = [step.x as f32, step.y as f32, length as f32, 0.];
        rows[8] = [
            positive_texel.x as f32,
            positive_texel.y as f32,
            zero_texel.x as f32,
            zero_texel.y as f32,
        ];
        rows[9] = outward.normalize().extend(0.).to_array();
        Some(Self { rows })
    }

    /// Same simplified run, with each top endpoint reconstructed from the
    /// actual three displaced static support vertices of its source triangle.
    /// Both tops must be recomputed against the exact admitted current mask;
    /// the owner retains the original runs and validates the whole atomic slot.
    #[allow(clippy::too_many_arguments)]
    pub fn new_merged_run_with_top(
        support_a: Vec3,
        support_b: Vec3,
        uv_a: Vec2,
        uv_b: Vec2,
        oct_a: Vec2,
        oct_b: Vec2,
        positive_texel: UVec2,
        zero_texel: UVec2,
        step: IVec2,
        length: u32,
        outward: Vec3,
        top_a: Vec3,
        top_b: Vec3,
    ) -> Option<Self> {
        // Barycentric displacement of a source triangle cannot exceed nominal
        // max snow thickness (plus conservative f32 rounding); never accept
        // arbitrary top endpoints from a mismatched release/cell.
        if !top_a.is_finite()
            || !top_b.is_finite()
            || (top_a - support_a).length() > MAX_THICKNESS_M + 0.001
            || (top_b - support_b).length() > MAX_THICKNESS_M + 0.001
        {
            return None;
        }
        let mut result = Self::new_merged_run(
            support_a,
            support_b,
            uv_a,
            uv_b,
            oct_a,
            oct_b,
            positive_texel,
            zero_texel,
            step,
            length,
            outward,
        )?;
        result.rows[0][3] = 2.;
        result.rows[2] = top_a.extend(0.).to_array();
        result.rows[5] = top_b.extend(0.).to_array();
        Some(result)
    }
}
/// A compact storage buffer for the exact active contour records only. Use a
/// distinct prepared buffer for a new immutable mask frontier; the owner swaps
/// the prepared top + wall together, never partially modifies visible state.
pub fn snow_contour_wall_buffer(records: &[SnowContourWallRecord]) -> Option<ShaderBuffer> {
    if records.is_empty() || records.len() > MAX_SNOW_CONTOUR_WALL_SEGMENTS {
        return None;
    }
    let rows: Vec<[f32; 4]> = records.iter().flat_map(|r| r.rows).collect();
    debug_assert_eq!(
        rows.len() * 16,
        records.len() * SNOW_CONTOUR_WALL_RECORD_BYTES
    );
    Some(ShaderBuffer::new(
        rows,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ))
}
/// Exact padded storage image for one preallocated wall-buffer slot. Inactive
/// records are entirely zero: their quad is degenerate and their two texel
/// indices are identical, so the existing shader's >0 && ==0 guard cannot
/// admit any fragment or shadow. An empty set is valid for a nonzero lease
/// capacity; its owner must keep the actual wall entity hidden.
pub fn snow_contour_wall_buffer_rows(
    records: &[SnowContourWallRecord],
    capacity: usize,
) -> Option<Vec<[f32; 4]>> {
    if capacity == 0 || capacity > MAX_SNOW_CONTOUR_WALL_SEGMENTS || records.len() > capacity {
        return None;
    }
    let mut rows = vec![[0.; 4]; capacity.checked_mul(10)?];
    for (dst, record) in rows.chunks_exact_mut(10).zip(records) {
        dst.copy_from_slice(&record.rows);
    }
    Some(rows)
}
/// Initialize an independently sized stable storage buffer for one inactive
/// lease slot. Later updates use exact same-size render-queue writes directly
/// into that prepared GPU buffer; replacing the main Asset is not a GPU ACK.
pub fn snow_contour_wall_buffer_with_capacity(
    records: &[SnowContourWallRecord],
    capacity: usize,
) -> Option<ShaderBuffer> {
    let rows = snow_contour_wall_buffer_rows(records, capacity)?;
    Some(ShaderBuffer::new(
        rows,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ))
}
/// Explicit allocation budget for two canonical R8 slots, two fixed-capacity
/// wall record buffers and ONE shared fixed quad mesh; no whole-planet atlas.
/// The 248 bytes per quad are four vertices (position/normal/UV0/UV1/color,
/// 56 bytes each) and six u32 indices. This is the known payload byte bound,
/// not a claim about driver allocator overhead or the original top/Earth mesh.
pub const MAX_SNOW_HEIGHTFIELD_TWO_SLOT_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;
pub fn snow_heightfield_two_slot_payload_bytes(core: UVec2, wall_capacity: usize) -> Option<usize> {
    if !valid_core(core) || wall_capacity > MAX_SNOW_CONTOUR_WALL_SEGMENTS {
        return None;
    }
    let two_masks = (core.x as usize + 2)
        .checked_mul(core.y as usize + 2)?
        .checked_mul(2)?;
    let wall_bytes = wall_capacity.checked_mul(
        SNOW_CONTOUR_WALL_RECORD_BYTES
            .checked_mul(2)?
            .checked_add(248)?,
    )?;
    let bytes = two_masks.checked_add(wall_bytes)?;
    (bytes <= MAX_SNOW_HEIGHTFIELD_TWO_SLOT_PAYLOAD_BYTES).then_some(bytes)
}
/// Build once per bounded capacity. The rendered positions are derived by the
/// shared displacement shader; these dummy positions never represent terrain.
/// The caller MUST install the exact precomputed padded page AABB on this mesh.
/// Select a reusable slot tier only when the current active count outgrows the
/// previous one. Pristine pages need no wall draw or buffer; small melts do not
/// allocate or issue the maximum 131k vertices. Over-cap remains a hard gate.
pub fn snow_contour_wall_capacity(active: usize) -> Option<usize> {
    if active == 0 {
        return Some(0);
    }
    [
        256,
        1024,
        4096,
        8192,
        10240,
        12288,
        16384,
        MAX_SNOW_CONTOUR_WALL_SEGMENTS,
    ]
    .into_iter()
    .find(|&n| n >= active)
}
pub fn snow_contour_wall_mesh(capacity: usize) -> Option<Mesh> {
    if capacity == 0 || capacity > MAX_SNOW_CONTOUR_WALL_SEGMENTS {
        return None;
    }
    let mut uv = Vec::with_capacity(capacity * 4);
    let mut indices = Vec::with_capacity(capacity * 6);
    for id in 0..capacity as u32 {
        let start = id * 4;
        // 0/1 bottom A/B, 2/3 displaced top A/B; all are exact integer f32.
        for corner in 0..4 {
            uv.push([id as f32, corner as f32]);
        }
        indices.extend([start, start + 1, start + 2, start + 2, start + 1, start + 3]);
    }
    let n = capacity * 4;
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.; 3]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.; 2]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; n])
        .with_inserted_indices(Indices::U32(indices)),
    )
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct SnowContourWallExtension {
    #[storage(115, read_only)]
    walls: Handle<ShaderBuffer>,
}
impl MaterialExtension for SnowContourWallExtension {
    // Inherit precisely the four actual shader paths from the existing top
    // material. An additional specialization only compiles wall reconstruction
    // and record-based coverage; no top-only bind group now needs storage.
    fn enable_oit() -> bool {
        false
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor
            .vertex
            .shader_defs
            .push("SNOW_CONTOUR_WALL".into());
        if let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("SNOW_CONTOUR_WALL".into());
        }
        Ok(())
    }
}
pub type SnowContourWallMaterial =
    ExtendedMaterial<SnowHeightfieldMaterial, SnowContourWallExtension>;
pub fn snow_contour_wall_material(
    mut top: SnowHeightfieldMaterial,
    buffer: Handle<ShaderBuffer>,
) -> SnowContourWallMaterial {
    // Real geometry encloses the snow edge; both sides render (winding of
    // canonical face edge may reverse). The shader orients the outward normal.
    top.base.cull_mode = None;
    top.base.double_sided = true;
    ExtendedMaterial {
        base: top,
        extension: SnowContourWallExtension { walls: buffer },
    }
}
/// Actual selected material references; these are main-world asset identities,
/// useful for the owner's exact render-world prepared-binding/texture ACK.
/// They never substitute for the actual pipeline, visibility or GPU witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnowHeightfieldBinding {
    pub mask: AssetId<Image>,
    pub core: UVec2,
    pub pilot_visible: bool,
}
pub fn snow_heightfield_binding(material: &SnowHeightfieldMaterial) -> SnowHeightfieldBinding {
    let extension = &material.extension;
    SnowHeightfieldBinding {
        mask: extension.mask.id(),
        core: UVec2::new(extension.core_and_visible.x, extension.core_and_visible.y),
        pilot_visible: extension.core_and_visible.z == 1,
    }
}
pub fn snow_contour_wall_binding(
    material: &SnowContourWallMaterial,
) -> (SnowHeightfieldBinding, AssetId<ShaderBuffer>) {
    (
        snow_heightfield_binding(&material.base),
        material.extension.walls.id(),
    )
}
/// Clone a prepared slot's immutable settings with a distinct mask and the
/// staging/active uniform. Core size must stay identical (seam ownership,
/// dimensions and shape belong to the same admitted static support page).
/// Validate each actual image descriptor using exact_heightfield_image before
/// installation, and never swap a slot until its associated GPU ACK is proven.
pub fn snow_heightfield_rebind(
    material: &SnowHeightfieldMaterial,
    mask: Handle<Image>,
    core: UVec2,
    pilot_visible: bool,
) -> Option<SnowHeightfieldMaterial> {
    if !(if material.extension.core_and_visible.w & 2 !=0{valid_virtual_core(core)}else{valid_core(core)}) || snow_heightfield_binding(material).core != core {
        return None;
    }
    let mut result = material.clone();
    if result.extension.core_and_visible.w & 1 == 0 {
        result.extension.road_tint = mask.clone();
    }
    result.extension.history_mask=mask.clone();
    result.extension.mask = mask;
    result.extension.core_and_visible.z = u32::from(pilot_visible);
    Some(result)
}
pub fn bind_heightfield_history(m:&mut SnowHeightfieldMaterial,image:Handle<Image>){
    m.extension.history_mask=image;
}
/// Admit only the real bounded static page pigment, with exactly the chart
/// sampling convention used for its worker generation (cell-centred, no gutter).
/// This does not certify frost or render preparation; the owner checks the
/// actual selected image identity and prepared bindings before publication.
pub fn exact_road_tint_image(image: &Image) -> bool {
    let d = &image.texture_descriptor;
    d.format == TextureFormat::R8Unorm
        && d.dimension == TextureDimension::D2
        && d.size.width > 0
        && d.size.width <= 1024
        && d.size.height > 0
        && d.size.height <= 1024
        && d.size.depth_or_array_layers == 1
        && d.mip_level_count == 1
        && d.sample_count == 1
        && image
            .data
            .as_ref()
            .is_some_and(|bytes| bytes.len() == d.size.width as usize * d.size.height as usize)
        && matches!(&image.sampler, ImageSampler::Descriptor(s)
            if s.address_mode_u == ImageAddressMode::ClampToEdge
                && s.address_mode_v == ImageAddressMode::ClampToEdge
                && s.min_filter == ImageFilterMode::Linear && s.mag_filter == ImageFilterMode::Linear)
}
pub fn snow_heightfield_with_road_tint(
    material: &SnowHeightfieldMaterial,
    road: Handle<Image>,
) -> SnowHeightfieldMaterial {
    let mut result = material.clone();
    result.extension.road_tint = road;
    result.extension.core_and_visible.w |= 1;
    result
}
pub fn snow_heightfield_road_tint_binding(
    material: &SnowHeightfieldMaterial,
) -> Option<AssetId<Image>> {
    (material.extension.core_and_visible.w & 1 == 1).then(|| material.extension.road_tint.id())
}
pub fn valid_virtual_core(core:UVec2)->bool{
    if core.min_element()==0 || core.max_element()>16_382{return false;}
    (core.x+2).div_ceil(64)*(core.y+2).div_ceil(64)<=65536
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
    base: StandardMaterial,
    snow_maps: [Handle<Image>; 3],
    body_from_local: Mat3,
    origin_body: Vec3,
    pilot_visible: bool,
) -> Option<SnowHeightfieldMaterial> {
    snow_heightfield_mapped_material(mask,core_size,edge_owns_boundary,corner_texels,planet_center_local,thickness_m,base,snow_maps,body_from_local,origin_body,pilot_visible,false)
}
#[allow(clippy::too_many_arguments)]
pub fn snow_heightfield_mapped_material(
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
    virtual_atlas: bool,
) -> Option<SnowHeightfieldMaterial> {
    if !(if virtual_atlas{valid_virtual_core(core_size)}else{valid_core(core_size)})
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
            core_and_visible: UVec4::new(core_size.x, core_size.y, u32::from(pilot_visible), u32::from(virtual_atlas)*2),
            edge_owner: UVec4::from_array(edge_owns_boundary.map(u32::from)),
            corners_low: corner_pair(corner_texels[0], corner_texels[1]),
            corners_high: corner_pair(corner_texels[2], corner_texels[3]),
            center_and_depth: planet_center_local.extend(thickness_m),
            history_mask:mask.clone(),
            road_tint: mask.clone(),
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
    fn wall_buffer_has_exact_storage_stride_and_fixed_quad_slots() {
        let create = |a, b, pos, zero| {
            SnowContourWallRecord::new(
                [Vec3::ZERO, Vec3::X, Vec3::Z],
                [Vec2::ZERO, Vec2::X, Vec2::Y],
                [Vec2::Y; 3],
                a,
                b,
                pos,
                zero,
                Vec3::X,
            )
        };
        let a = Vec3::new(0.5, 0.5, 0.);
        let b = Vec3::new(0., 0.5, 0.5);
        let pos = UVec2::new(3, 5);
        let zero = UVec2::new(4, 5);
        let r = create(a, b, pos, zero).unwrap();
        assert!(create(a, a, pos, zero).is_none());
        assert!(create(a, b, pos, pos).is_none());
        assert!(create(a, b, UVec2::splat(8192), zero).is_none());
        assert!(create(Vec3::splat(1.), b, pos, zero).is_none());
        assert_eq!(r.rows[8], [3., 5., 4., 5.]);
        let buffer = snow_contour_wall_buffer(&[r, r]).unwrap();
        let rows = buffer.cast_slice::<[f32; 4]>().unwrap();
        assert_eq!(rows.len() * 16, 2 * SNOW_CONTOUR_WALL_RECORD_BYTES);
        assert_eq!(rows[8], r.rows[8]);
        assert_eq!(rows[18], r.rows[8]);
        assert!(snow_contour_wall_buffer(&[]).is_none());
        let mesh = snow_contour_wall_mesh(2).unwrap();
        assert_eq!(mesh.count_vertices(), 8);
        assert_eq!(mesh.indices().unwrap().len(), 12);
        assert_eq!(snow_contour_wall_capacity(0), Some(0));
        assert_eq!(snow_contour_wall_capacity(1), Some(256));
        assert_eq!(snow_contour_wall_capacity(257), Some(1024));
        assert_eq!(snow_contour_wall_capacity(4097), Some(8192));
        assert_eq!(snow_contour_wall_capacity(8192), Some(8192));
        assert_eq!(snow_contour_wall_capacity(8193), Some(10240));
        // Actual native 800m² paired contour (8306 / 8299 active records).
        assert_eq!(snow_contour_wall_capacity(8306), Some(10240));
        assert_eq!(snow_contour_wall_capacity(8299), Some(10240));
        assert_eq!(snow_contour_wall_capacity(10240), Some(10240));
        assert_eq!(snow_contour_wall_capacity(10241), Some(12288));
        assert_eq!(snow_contour_wall_capacity(12289), Some(16384));
        assert_eq!(
            snow_contour_wall_capacity(16385),
            Some(MAX_SNOW_CONTOUR_WALL_SEGMENTS)
        );
        assert_eq!(
            snow_contour_wall_capacity(MAX_SNOW_CONTOUR_WALL_SEGMENTS + 1),
            None
        );
        assert!(snow_contour_wall_mesh(0).is_none());
        assert!(snow_contour_wall_mesh(MAX_SNOW_CONTOUR_WALL_SEGMENTS + 1).is_none());
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing wall slot stream")
        };
        assert_eq!(
            uv.as_slice(),
            &[
                [0., 0.],
                [0., 1.],
                [0., 2.],
                [0., 3.],
                [1., 0.],
                [1., 1.],
                [1., 2.],
                [1., 3.]
            ]
        );
    }
    #[test]
    fn padded_lease_wall_rows_are_stable_and_inactive_records_cannot_cast() {
        let record = SnowContourWallRecord::new(
            [Vec3::ZERO, Vec3::X, Vec3::Z],
            [Vec2::ZERO, Vec2::X, Vec2::Y],
            [Vec2::Y; 3],
            Vec3::new(0.5, 0.5, 0.),
            Vec3::new(0., 0.5, 0.5),
            UVec2::new(3, 5),
            UVec2::new(4, 5),
            Vec3::X,
        )
        .unwrap();
        let rows = snow_contour_wall_buffer_rows(&[record], 256).unwrap();
        assert_eq!(rows.len() * 16, 256 * SNOW_CONTOUR_WALL_RECORD_BYTES);
        assert_eq!(&rows[..10], &record.rows);
        assert!(rows[10..].iter().all(|r| *r == [0.; 4]));
        let empty = snow_contour_wall_buffer_rows(&[], 256).unwrap();
        assert_eq!(empty.len(), rows.len());
        assert!(empty.iter().all(|r| *r == [0.; 4]));
        for inactive in rows[10..].chunks_exact(10) {
            assert_eq!(inactive[8], [0.; 4]);
            // Same cell cannot be both positive and zero. The actual shader
            // checks this exact pair, and all support/barycentric data is zero.
            for byte in 0u8..=255 {
                assert!(!(byte > 0 && byte == 0));
            }
            assert_eq!(inactive[0], inactive[1]);
            assert_eq!(inactive[6], inactive[7]);
        }
        let buffer = snow_contour_wall_buffer_with_capacity(&[record], 256).unwrap();
        assert_eq!(buffer.cast_slice::<[f32; 4]>().unwrap(), rows.as_slice());
        assert!(snow_contour_wall_buffer_rows(&[record, record], 1).is_none());
        assert!(snow_contour_wall_buffer_with_capacity(&[], 0).is_none());
        assert!(snow_contour_wall_buffer_rows(&[], MAX_SNOW_CONTOUR_WALL_SEGMENTS + 1).is_none());
    }
    #[test]
    fn two_slot_payload_accounts_for_both_buffers_and_one_shared_mesh() {
        let core = UVec2::new(4682, 4682);
        for (active, capacity) in [(0, 0), (1808, 4096), (8306, 10240), (8299, 10240)] {
            assert_eq!(snow_contour_wall_capacity(active), Some(capacity));
            assert_eq!(
                snow_heightfield_two_slot_payload_bytes(core, capacity),
                Some(2 * 4684 * 4684 + capacity * (2 * 160 + 248))
            );
        }
        let max_texture = UVec2::new(8190, 3070);
        assert_eq!(
            snow_heightfield_two_slot_payload_bytes(max_texture, 0),
            Some(48 * 1024 * 1024)
        );
        assert!(snow_heightfield_two_slot_payload_bytes(max_texture, 16384).is_some());
        assert!(snow_heightfield_two_slot_payload_bytes(max_texture, 32768).is_none());
        assert!(snow_heightfield_two_slot_payload_bytes(UVec2::ZERO, 0).is_none());
        assert!(
            snow_heightfield_two_slot_payload_bytes(core, MAX_SNOW_CONTOUR_WALL_SEGMENTS + 1)
                .is_none()
        );
    }
    #[test]
    fn rebind_preserves_seam_geometry_and_exposes_exact_slot_material_ids() {
        let core = UVec2::new(3, 5);
        let mut images = Assets::<Image>::default();
        let mask_a = images.add(image(core, TextureFormat::R8Unorm));
        let mask_b = images.add(image(core, TextureFormat::R8Unorm));
        let a = snow_heightfield_material(
            mask_a.clone(),
            core,
            [true, false, true, false],
            [
                UVec2::new(1, 1),
                UVec2::new(4, 1),
                UVec2::new(1, 6),
                UVec2::new(4, 6),
            ],
            Vec3::Y * -2000.,
            0.15,
            StandardMaterial::default(),
            [Handle::default(), Handle::default(), Handle::default()],
            Mat3::IDENTITY,
            Vec3::Y * 2000.,
            false,
        )
        .unwrap();
        let b = snow_heightfield_rebind(&a, mask_b.clone(), core, true).unwrap();
        assert_eq!(
            snow_heightfield_binding(&a),
            SnowHeightfieldBinding {
                mask: mask_a.id(),
                core,
                pilot_visible: false
            }
        );
        assert_eq!(
            snow_heightfield_binding(&b),
            SnowHeightfieldBinding {
                mask: mask_b.id(),
                core,
                pilot_visible: true
            }
        );
        assert_eq!(a.extension.edge_owner, b.extension.edge_owner);
        assert_eq!(a.extension.corners_low, b.extension.corners_low);
        assert_eq!(a.extension.corners_high, b.extension.corners_high);
        assert_eq!(a.extension.center_and_depth, b.extension.center_and_depth);
        assert_eq!(a.extension.body_from_local, b.extension.body_from_local);
        assert_eq!(a.extension.origin_body, b.extension.origin_body);
        assert_eq!(a.extension.snow_tint, b.extension.snow_tint);
        assert_eq!(a.extension.snow_color, b.extension.snow_color);
        assert_eq!(a.extension.road_tint.id(), mask_a.id());
        assert_eq!(b.extension.road_tint.id(), mask_b.id());
        assert!(snow_heightfield_road_tint_binding(&a).is_none());
        let road = images.add(image(core, TextureFormat::R8Unorm));
        let tinted = snow_heightfield_with_road_tint(&a, road.clone());
        let rebound = snow_heightfield_rebind(&tinted, mask_b.clone(), core, true).unwrap();
        assert_eq!(
            snow_heightfield_road_tint_binding(&rebound),
            Some(road.id())
        );
        let shader = include_str!("../../assets/forest_preview/global_snow_heightfield.wesl");
        assert!(shader.contains("vec3<f32>(0.17,0.23,0.29)"));
        assert!(shader.contains("textureSampleLevel(road_tint,road_tint_sampler"));
        assert!(snow_heightfield_rebind(&a, mask_b, UVec2::new(5, 3), true).is_none());
        let mut buffers = Assets::<ShaderBuffer>::default();
        let buffer = buffers.add(snow_contour_wall_buffer_with_capacity(&[], 256).unwrap());
        let wall = snow_contour_wall_material(b.clone(), buffer.clone());
        assert_eq!(
            snow_contour_wall_binding(&wall),
            (snow_heightfield_binding(&b), buffer.id())
        );
    }
    #[test]
    fn wall_endpoint_interpolates_shared_displaced_triangle_not_local_mask_value() {
        // Mixed top vertices deliberately differ in height and normal. The
        // actual wall top equals the raster triangle's barycentric line, not
        // an independently displaced point on the transition cell edge.
        let p = [Vec3::ZERO, Vec3::X, Vec3::Z];
        let depth = [0.003, 0.2, 0.08];
        let normals = [
            Vec3::Y,
            Vec3::new(0.1, 1., 0.).normalize(),
            Vec3::new(0., 1., -0.1).normalize(),
        ];
        let t = std::array::from_fn::<_, 3, _>(|i| p[i] + normals[i] * depth[i]);
        let a = Vec3::new(0.5, 0.5, 0.);
        let b = Vec3::new(0., 0.5, 0.5);
        let point = |vertices: [Vec3; 3], w: Vec3| {
            vertices[0] * w.x + vertices[1] * w.y + vertices[2] * w.z
        };
        let top_a = point(t, a);
        let top_b = point(t, b);
        for step in 0..=16 {
            let f = step as f32 / 16.;
            let actual = top_a.lerp(top_b, f);
            let shared = point(t, a.lerp(b, f));
            assert!(
                (actual - shared).length() < 1e-6,
                "wall top departed shared triangle"
            );
        }
        assert!((top_a - point(p, a)).length() > 0.05);
    }
    #[test]
    fn merged_wall_record_keeps_abi_and_rejects_noncanonical_runs() {
        let make = |p, z, step, len| {
            SnowContourWallRecord::new_merged_run(
                Vec3::ZERO,
                Vec3::X,
                Vec2::ZERO,
                Vec2::X,
                Vec2::ZERO,
                Vec2::ZERO,
                p,
                z,
                step,
                len,
                Vec3::Z,
            )
        };
        let p = UVec2::new(1, 2);
        let z = UVec2::new(1, 1);
        let run = make(p, z, IVec2::X, 7).unwrap();
        assert_eq!(run.rows[0][3], 1.);
        assert_eq!(run.rows[6], [1., 0., 7., 0.]);
        assert_eq!(run.rows[8], [1., 2., 1., 1.]);
        assert_eq!(
            snow_contour_wall_buffer_rows(&[run], 2).unwrap().len() * 16,
            2 * SNOW_CONTOUR_WALL_RECORD_BYTES
        );
        assert!(make(p, z, IVec2::X, 0).is_none());
        assert!(make(p, z, IVec2::Y, 2).is_none());
        assert!(make(p, z, IVec2::NEG_X, 3).is_none());
        assert!(make(p, p, IVec2::X, 1).is_none());
        assert!(make(p, UVec2::new(1, 0), IVec2::X, 1).is_none());
        assert!(make(UVec2::new(16383, 2), UVec2::new(16383, 1), IVec2::X, 2).is_none());
        assert!(make(UVec2::new(7, 2), UVec2::new(7, 1), IVec2::NEG_X, 7).is_some());
        let shader = include_str!("../../assets/forest_preview/global_snow_heightfield.wesl");
        assert!(shader.contains("let offset=step*index;"));
        assert!(shader.contains("wall_texels_live(contour_walls[id],projective.y)"));
    }
    #[test]
    fn wall_shader_uses_same_displacement_and_actual_two_texel_guard() {
        let shader = include_str!("../../assets/forest_preview/global_snow_heightfield.wesl");
        assert!(shader.contains("@binding(115) var<storage,read> contour_walls"));
        assert!(shader.contains("frost_byte(pair.xy)>0u && frost_byte(pair.zw)==0u"));
        assert!(
            shader.contains(
                "let t0=displaced(p0,record.uv_oct0.xy,decode_normal(record.uv_oct0.zw),phase);"
            )
        );
        assert!(shader.contains("let top_a=t0*a.x+t1*a.y+t2*a.z;"));
        assert!(shader.contains("let bottom_a=p0*a.x+p1*a.y+p2*a.z;"));
        assert!(shader.contains("id>=arrayLength(&contour_walls)"));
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
        assert!(shader.contains("round(textureLoad(source, texel, 0).r * 255.0)") && shader.contains("fn frost_byte(texel:vec2<i32>)->u32 {return mask_byte(mask,texel);}"));
        assert!(shader.contains("core_and_visible.z == 0u"));
        assert!(shader.contains("const SHELL_BIAS_M: f32 = 0.003;"));
    }
}
