//! E247 native preview terrain. All heights are queried from the immutable
//! ForestSurfaceV1 Patch. The opaque snow shell shrinks orthogonally into the
//! immutable earth beneath it. Earth vertices, normals, world support and
//! the hydrostatic shoreline never move; the lakes retain their visual blend.
use crate::{
    HALF, Patch, Player,
    preview_layout::{path_distance, path_width},
    preview_micro_contour::{
        ContourChart, ContourCorner, ContourError, ContourMesh, ContourSupport, build_micro_contour,
    },
    thaw::FrostCell,
};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::collections::{BTreeMap, BTreeSet};

// Presentation mesh subdivision for this bounded interactive prototype, not a
// saved gameplay parameter. Every edge vertex is sampled at identical world
// coordinates (including adjacent tiles), so the material cannot crack.
const TILES: usize = 10;
const STEPS: usize = 28;
const CELLS: usize = TILES * STEPS;
const STEP_M: f32 = 2.0 * HALF / CELLS as f32;
const WATER_BIAS: f32 = 0.018;
// Preview-only shell thickness, not a change to the authoritative collision
// height or an extra volume. In the future read the nominal world profile.
const SNOW_DEPTH_M: f32 = 0.15;
// Presentation only: a full-byte visual melt takes this long. The authoritative
// frost quantity/heat radius is unchanged. Coalesce GPU colour updates to ~30 Hz.
const MELT_SECONDS: f32 = 0.34;
const COLOUR_INTERVAL: f32 = 1.0 / 30.0;
// One patch-space texture for all 100 immutable earth tiles, not a repeating
// grass bitmap. At 280m / 2048 pixels it resolves detail below the mesh grid.
// Road distance is precomputed at half-meter spacing to avoid a whole graph
// search per pixel; the material itself is evaluated at full pixel density.
const EARTH_TEX_SIDE: usize = 2048;
const ROAD_FIELD_SIDE: usize = 2 * CELLS + 1;
// The former 2.5cm local visual grid is retained for regression comparisons
// and conservative dirty padding; native refined uploads use exact contours.
const MICRO_STEPS: usize = 40;
const MICRO_STEP: f32 = STEP_M / MICRO_STEPS as f32;
const MICRO_SIDE: usize = MICRO_STEPS + 1;
const MICRO_PAD: f32 = MICRO_STEP * 4.0;

type Rgba = [f32; 4];

#[derive(Clone, Copy)]
struct Palette {
    xy: Vec2, // world x/z
    summer: Rgba,
    winter: Rgba,
}
impl Palette {
    fn colour(self, frost: u8) -> Rgba {
        let t = smooth(0.0, 1.0, frost as f32 / 255.0);
        mix(self.summer, self.winter, t)
    }
}

/// The displayed value is local to this exact vertex. A vertex whose
/// authoritative frost byte never changed cannot melt merely because another
/// vertex (even in the same tile) changed.
#[derive(Clone, Copy, Debug)]
struct VisualFrost {
    target: u8,
    visible: f32,
    uploaded: u8,
}
impl VisualFrost {
    fn new(frost: u8) -> Self {
        Self {
            target: frost,
            visible: frost as f32,
            uploaded: frost,
        }
    }
    fn set_target(&mut self, frost: u8) {
        self.target = frost;
    }
    fn active(self) -> bool {
        self.visible != self.target as f32
    }
    fn advance(&mut self, dt: f32) -> bool {
        let target = self.target as f32;
        let amount = dt.max(0.0) * 255.0 / MELT_SECONDS;
        self.visible = if self.visible > target {
            (self.visible - amount).max(target)
        } else {
            (self.visible + amount).min(target)
        };
        let byte = self.visible.round().clamp(0.0, 255.0) as u8;
        let dirty = self.uploaded != byte;
        self.uploaded = byte;
        dirty
    }
}

/// Immutable support coordinates for the *visual* thin snow mesh. The snow
/// never scales a whole tile towards its pivot; each vertex moves along its
/// own normal towards that vertex's unchanged earth support.
struct SnowShell {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
}
impl SnowShell {
    fn positions(&self, frost: &[VisualFrost]) -> Vec<[f32; 3]> {
        self.positions
            .iter()
            .zip(&self.normals)
            .zip(frost)
            .map(|((base, normal), f)| snow_position(*base, *normal, f.uploaded))
            .collect()
    }
}
fn snow_position(base: [f32; 3], normal: [f32; 3], frost: u8) -> [f32; 3] {
    (Vec3::from_array(base) + Vec3::from_array(normal) * (SNOW_DEPTH_M * frost as f32 / 255.0))
        .to_array()
}
fn snow_colour(palette: Palette, frost: u8) -> Rgba {
    let mut colour = palette.winter;
    // Not an opacity ramp. Bevy's AlphaMode::Mask discards the fully clear
    // sample, and every remaining snow sample renders as opaque PBR.
    if frost == 0 {
        colour[3] = 0.;
    }
    colour
}

/// Visual cache only. `Patch` owns the authoritative sparse frost state.
#[derive(Component)]
pub struct GroundMesh {
    handle: Handle<Mesh>,
    min: Vec2,
    max: Vec2,
    palette: Vec<Palette>,
    frost: Vec<VisualFrost>,
    animating: bool,
    shell: Option<SnowShell>,
    refined: BTreeSet<usize>,
}
fn frost_byte(patch: &Patch, xy: Vec2) -> u8 {
    (patch.frost(xy.x, xy.y).clamp(0.0, 1.0) * 255.0).round() as u8
}
fn smooth(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn lin(v: u8) -> f32 {
    let s = v as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}
fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    [lin(r), lin(g), lin(b), 1.0]
}

// Seed-independent *visual* grain. It is not a landform/biome generator and
// cannot alter the level design. Continuous value noise avoids obvious grid
// seams or periodic stripes in an otherwise quiet hand-painted palette.
fn hash(x: i32, z: i32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b9) ^ (z as u32).wrapping_mul(0x85eb_ca6b);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846c_a68b);
    n ^= n >> 16;
    (n >> 8) as f32 / 16_777_215.0
}
fn grain(x: f32, z: f32, scale: f32) -> f32 {
    let x = x / scale;
    let z = z / scale;
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let tx = smooth(0.0, 1.0, x - x.floor());
    let tz = smooth(0.0, 1.0, z - z.floor());
    let a = hash(ix, iz) * (1.0 - tx) + hash(ix + 1, iz) * tx;
    let b = hash(ix, iz + 1) * (1.0 - tx) + hash(ix + 1, iz + 1) * tx;
    a * (1.0 - tz) + b * tz
}

/// Continuous patch UVs. Two copies of a tile boundary get exactly the same
/// UV; snow's original repeated Claude texture uses its own separate UVs.
fn earth_uv(x: f32, z: f32) -> [f32; 2] {
    [(x + HALF) / (2.0 * HALF), (z + HALF) / (2.0 * HALF)]
}

struct RoadField {
    values: Vec<[f32; 2]>,
}
impl RoadField {
    fn new() -> Self {
        let span = 2. * HALF;
        let mut values = Vec::with_capacity(ROAD_FIELD_SIDE * ROAD_FIELD_SIDE);
        for z in 0..ROAD_FIELD_SIDE {
            let wz = -HALF + span * z as f32 / (ROAD_FIELD_SIDE - 1) as f32;
            for x in 0..ROAD_FIELD_SIDE {
                let wx = -HALF + span * x as f32 / (ROAD_FIELD_SIDE - 1) as f32;
                values.push([path_distance(wx, wz), path_width(wx, wz).max(0.01)]);
            }
        }
        Self { values }
    }
    fn sample(&self, x: f32, z: f32) -> [f32; 2] {
        let [u, v] = earth_uv(x, z);
        let x = u.clamp(0., 1.) * (ROAD_FIELD_SIDE - 1) as f32;
        let z = v.clamp(0., 1.) * (ROAD_FIELD_SIDE - 1) as f32;
        let ix = (x.floor() as usize).min(ROAD_FIELD_SIDE - 2);
        let iz = (z.floor() as usize).min(ROAD_FIELD_SIDE - 2);
        let (tx, tz) = (x - ix as f32, z - iz as f32);
        let a = self.values[iz * ROAD_FIELD_SIDE + ix];
        let b = self.values[iz * ROAD_FIELD_SIDE + ix + 1];
        let c = self.values[(iz + 1) * ROAD_FIELD_SIDE + ix];
        let d = self.values[(iz + 1) * ROAD_FIELD_SIDE + ix + 1];
        std::array::from_fn(|k| {
            (a[k] * (1. - tx) + b[k] * tx) * (1. - tz) + (c[k] * (1. - tx) + d[k] * tx) * tz
        })
    }
}

/// Art-space sRGB mixing: the resulting bytes are uploaded as an sRGB texture
/// and converted to linear by the renderer. This keeps the hand-picked grass
/// and clay palette independent of the white snow material.
fn pigment(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t.clamp(0., 1.))
}
fn earth_texel(x: f32, z: f32, distance: f32, width: f32) -> [u8; 4] {
    // De-correlated, world anchored scales plus warped clump boundaries. A
    // scene has sunny yellow-green grass, shady moss and sparse bare earth,
    // instead of one flat green palette or a repeated tile of stripes.
    let warp_x = grain(x + 76.3, z - 11.4, 8.5) - 0.5;
    let warp_z = grain(x - 19.7, z + 81.2, 8.5) - 0.5;
    let broad = grain(x + warp_x * 5., z + warp_z * 5., 19.);
    let clumps = grain(x + warp_x * 1.4 + 128., z + warp_z * 1.4 - 93., 3.9);
    let tussock = grain(x * 1.17 - 7.3, z * 0.82 + 43.1, 0.62);
    let fleck = grain(x + 31.7, z - 48.9, 0.245);
    let moisture = grain(x - 152.2, z - 59.7, 7.8);
    let vegetation = broad * 0.53 + clumps * 0.32 + tussock * 0.15;

    let moss = pigment([57., 86., 44.], [93., 122., 62.], tussock);
    let grass = pigment([87., 122., 56.], [149., 167., 81.], vegetation);
    let mut field = pigment(grass, moss, smooth(0.44, 0.83, moisture) * 0.68);
    // Warm small clusters of grass tips are sparse, not an all-over noise.
    let tips = smooth(0.63, 0.91, fleck) * smooth(0.31, 0.77, tussock);
    field = pigment(field, [168., 176., 91.], tips * 0.38);
    let soil_warmth = pigment([113., 93., 59.], [152., 125., 79.], broad);
    let sparse =
        smooth(0.62, 0.86, clumps * 0.69 + tussock * 0.31) * (1.0 - smooth(0.32, 0.62, moisture));
    field = pigment(field, soil_warmth, sparse * 0.80);
    field = std::array::from_fn(|k| field[k] * (0.90 + fleck * 0.18));

    // Irregular dirt shoulders. Wider paths carry two soft, compacted wheel
    // ruts on opposing sides, since the route distance is unsigned. Narrow
    // footpaths wear their centre instead. Rut strength varies along routes.
    let width = width.max(0.01);
    let irregular_edge = width + warp_x * 0.42 + (clumps - 0.5) * 0.27;
    let path_weight = 1.0 - smooth(irregular_edge - 0.24, irregular_edge + 0.46, distance);
    let q = distance / width;
    let wide = smooth(1.35, 2.12, width);
    let tire_rut = 1.0 - smooth(0.07, 0.22, (q - 0.56).abs());
    let single_track = 1.0 - smooth(0.11, 0.65, q);
    let worn = tire_rut * wide + single_track * (1. - wide);
    let clay = pigment(
        [132., 92., 56.],
        [185., 143., 92.],
        broad * 0.56 + clumps * 0.44,
    );
    let mut track = pigment(clay, [103., 77., 50.], worn * (0.23 + moisture * 0.23));
    track = pigment(track, [191., 166., 115.], (1. - worn) * tussock * 0.23);
    // Tiny scattered flat pebble pigment and packed-soil aggregates. No
    // geometry, collision or vegetation is added by the texture.
    let pebble = smooth(0.74, 0.94, fleck) * smooth(0.54, 0.87, tussock);
    track = pigment(track, [214., 194., 151.], pebble * 0.52);
    track = std::array::from_fn(|k| track[k] * (0.88 + fleck * 0.21));
    // Occasional grass between the ruts, not an artificial uniform stripe.
    let ridge =
        (1.0 - smooth(0.10, 0.30, q)) * smooth(0.48, 0.79, clumps * 0.72 + tussock * 0.28) * wide;
    track = pigment(track, field, ridge * 0.50);
    let base = pigment(field, track, path_weight);
    [
        base[0].round().clamp(0., 255.) as u8,
        base[1].round().clamp(0., 255.) as u8,
        base[2].round().clamp(0., 255.) as u8,
        255,
    ]
}

/// Append conventional, linear-light averaged mip levels for a single RGBA8
/// texture (single layer, mip-major layout). The 2048 texture plus all levels
/// totals 21.33 MiB, and no new textures are allocated during gameplay.
fn append_earth_mips(bytes: &mut Vec<u8>, side: usize) -> u32 {
    assert!(side.is_power_of_two());
    assert_eq!(bytes.len(), side * side * 4);
    let linear: [f32; 256] = std::array::from_fn(|i| lin(i as u8));
    let encode = |v: f32| -> u8 {
        let srgb = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (srgb * 255.).round().clamp(0., 255.) as u8
    };
    let mut start = 0;
    let mut width = side;
    let mut levels = 1;
    bytes.reserve(side * side * 4 / 3);
    while width > 1 {
        let next_start = bytes.len();
        for z in (0..width).step_by(2) {
            for x in (0..width).step_by(2) {
                let a = start + (z * width + x) * 4;
                let indices = [a, a + 4, a + width * 4, a + width * 4 + 4];
                let rgb: [u8; 3] = std::array::from_fn(|k| {
                    let sum: f32 = indices.iter().map(|&i| linear[bytes[i + k] as usize]).sum();
                    encode(sum * 0.25)
                });
                bytes.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        start = next_start;
        width /= 2;
        levels += 1;
    }
    levels
}

fn bake_earth_texture() -> Image {
    let started = std::time::Instant::now();
    let road = RoadField::new();
    let mut bytes = Vec::with_capacity(EARTH_TEX_SIDE * EARTH_TEX_SIDE * 4 * 4 / 3);
    let step = 2. * HALF / EARTH_TEX_SIDE as f32;
    for z in 0..EARTH_TEX_SIDE {
        let wz = -HALF + (z as f32 + 0.5) * step;
        for x in 0..EARTH_TEX_SIDE {
            let wx = -HALF + (x as f32 + 0.5) * step;
            let [distance, width] = road.sample(wx, wz);
            bytes.extend_from_slice(&earth_texel(wx, wz, distance, width));
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: EARTH_TEX_SIDE as u32,
            height: EARTH_TEX_SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    let levels = append_earth_mips(
        image.data.as_mut().expect("CPU earth texture"),
        EARTH_TEX_SIDE,
    );
    image.texture_descriptor.mip_level_count = levels;
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::ClampToEdge;
    sampler.address_mode_v = ImageAddressMode::ClampToEdge;
    sampler.lod_max_clamp = (levels - 1) as f32;
    sampler.anisotropy_clamp = 4;
    image.sampler = ImageSampler::Descriptor(sampler);
    info!(
        "FOREST_EARTH_TEXTURE {}x{} unique world-UV patch, {} mip levels, baked in {:.3}s",
        EARTH_TEX_SIDE,
        EARTH_TEX_SIDE,
        levels,
        started.elapsed().as_secs_f32()
    );
    image
}

fn earth_palette(x: f32, z: f32, normal: Vec3, near_water: bool) -> Palette {
    let broad = grain(x, z, 17.0);
    let mid = grain(x + 132.1, z - 92.4, 5.2);
    let fine = grain(x - 9.2, z + 28.3, 1.15);
    // Saturated spring foliage with understated, non-periodic patches.
    let tint = broad * 0.42 + mid * 0.38 + fine * 0.20;
    let slope = smooth(0.07, 0.38, 1.0 - normal.y);
    let mut green = mix(rgb(70, 111, 53), rgb(132, 166, 76), tint);
    // Warm grass tips over richer shady moss, instead of one flat lime plane.
    green = mix(green, rgb(164, 174, 87), smooth(0.66, 0.92, fine) * 0.20);
    green = mix(green, rgb(91, 112, 62), slope * 0.45);
    if near_water {
        green = mix(green, rgb(94, 120, 71), 0.38);
    }
    let mut snow = mix(
        rgb(211, 227, 236),
        rgb(248, 247, 241),
        broad * 0.48 + mid * 0.32 + fine * 0.20,
    );
    snow = mix(snow, rgb(183, 210, 225), slope * 0.35);
    let d = path_distance(x, z);
    let width = path_width(x, z).max(0.01);
    // Organic irregular path shoulders, visibly packed snow in winter and
    // warm earth after heating. Underlying heights remain identical.
    let edge_width = 0.34 + 0.26 * mid;
    let irregular_distance = d + (fine - 0.5) * 0.26;
    let path_weight = 1.0 - smooth(width - 0.22, width + edge_width, irregular_distance);
    let centre = 1.0 - smooth(width * 0.25, width * 0.94, irregular_distance);
    let path_earth = mix(rgb(123, 87, 56), rgb(177, 139, 94), tint);
    let path_earth = mix(path_earth, rgb(186, 152, 108), centre * 0.18);
    let path_snow = mix(rgb(141, 160, 173), rgb(190, 202, 205), tint);
    let path_snow = mix(path_snow, rgb(166, 184, 197), centre * 0.18);
    Palette {
        xy: Vec2::new(x, z),
        summer: mix(green, path_earth, path_weight),
        winter: mix(snow, path_snow, path_weight),
    }
}

fn lake_palette(x: f32, z: f32, depth: f32) -> Palette {
    let tint = grain(x + 32.0, z - 90.0, 11.0) * 0.72 + grain(x, z, 2.1) * 0.28;
    Palette {
        xy: Vec2::new(x, z),
        summer: {
            // The metre-wide local vertex grid needs a shorter colour ramp in
            // shallows. Keep the planetary depth limit and clear contact line.
            let shallow = mix(rgb(41, 171, 183), rgb(84, 197, 197), tint);
            let deep = mix(rgb(29, 103, 131), rgb(47, 127, 147), tint);
            let mut c = mix(shallow, deep, smooth(0., 2.15, depth));
            c[3] = 0.55 * smooth(0., 0.18, depth) + 0.17 * smooth(0., 1.65, depth);
            c
        },
        winter: mix(rgb(139, 191, 212), rgb(203, 231, 234), tint),
    }
}

fn mesh(
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colours: Vec<Rgba>,
    indices: Vec<u32>,
) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
    .with_inserted_indices(Indices::U32(indices))
}

fn build_cache(
    patch: &Patch,
    palette: Vec<Palette>,
    handle: Handle<Mesh>,
    min: Vec2,
    max: Vec2,
    shell: Option<SnowShell>,
) -> GroundMesh {
    let frost = palette
        .iter()
        .map(|p| VisualFrost::new(frost_byte(patch, p.xy)))
        .collect();
    GroundMesh {
        handle,
        min,
        max,
        palette,
        frost,
        animating: false,
        shell,
        refined: BTreeSet::new(),
    }
}
fn colours(patch: &Patch, palette: &[Palette]) -> Vec<Rgba> {
    palette
        .iter()
        .map(|p| p.colour(frost_byte(patch, p.xy)))
        .collect()
}

/// Each element describes the physical bed and, if below hydrostatic level,
/// the matching water surface at this same world sample.
#[derive(Clone, Copy)]
struct Sample {
    p: Vec3,
    water: Option<f32>,
}

// The winter mask is evaluated on the *raised* snow surface. Classifying
// wet vertices as zero would cut every mixed edge in half, independently
// of the actual intersection with the ice, exposing wedges of bare soil.
// Interpolate the signed separation around the material's 0.5 cutoff.
fn bank_snow_mask(sample: Sample, normal: Vec3) -> f32 {
    let Some(water) = sample.water else {
        return 1.;
    };
    let clearance = (sample.p.y - water) + SNOW_DEPTH_M * normal.y - WATER_BIAS;
    (0.5 + clearance / (2. * SNOW_DEPTH_M)).clamp(0., 1.)
}

/// Clip a single positively wound earth triangle at the hydrostatic shoreline.
/// The dry endpoints extrapolate the neighbouring water surface along the
/// same spherical reference. The <=1m interpolation is just rendering, and
/// cannot make a new gameplay water region.
fn clipped_water_triangle(tri: [Sample; 3]) -> Vec<Vec3> {
    let Some(wet) = tri.iter().find(|v| v.water.is_some()) else {
        return Vec::new();
    };
    let wy = wet.water.unwrap();
    let r = 2000.0_f32; // current preview reference; used only on <1m dry edges
    let wet_r2 = wet.p.x * wet.p.x + wet.p.z * wet.p.z;
    let level = (wy + r) * (1.0 + wet_r2 / (r * r)).sqrt();
    let water_y = tri.map(|v| {
        v.water
            .unwrap_or_else(|| level / (1.0 + (v.p.x * v.p.x + v.p.z * v.p.z) / (r * r)).sqrt() - r)
    });
    let mut poly = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        let a = tri[i];
        let b = tri[j];
        let a_in = a.water.is_some();
        let b_in = b.water.is_some();
        if a_in {
            poly.push(Vec3::new(a.p.x, water_y[i] + WATER_BIAS, a.p.z));
        }
        if a_in != b_in {
            let sa = if a_in {
                (water_y[i] - a.p.y).max(0.0001)
            } else {
                (water_y[i] - a.p.y).min(-0.0001)
            };
            let sb = if b_in {
                (water_y[j] - b.p.y).max(0.0001)
            } else {
                (water_y[j] - b.p.y).min(-0.0001)
            };
            let t = (sa / (sa - sb)).clamp(0.0, 1.0);
            let p = a.p.lerp(b.p, t);
            let y = water_y[i] + (water_y[j] - water_y[i]) * t;
            poly.push(Vec3::new(p.x, y + WATER_BIAS, p.z));
        }
    }
    poly
}

#[path = "shore_material.rs"]
mod shore_material;

use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GroundDetail {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    detail: Handle<Image>,
}
impl MaterialExtension for GroundDetail {
    fn fragment_shader() -> ShaderRef {
        "forest_preview/ground.wesl".into()
    }
}
pub type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundDetail>;

#[path = "ground_detail.rs"]
mod ground_detail;
use ground_detail::detail_array;

// Stamp habitat coverage only in a local neighbourhood. Stamps use max
// rather than addition so the result does not depend on placement order.
fn habitat_mask(cover: &crate::preview_layout::GroundCover) -> Vec<[f32; 2]> {
    let mut values = vec![[0.0_f32; 2]; (CELLS + 1).pow(2)];
    for (channel, sites, radius) in [(0, &cover.trees, 3.8_f32), (1, &cover.moss, 2.4)] {
        for &p in sites {
            let at = ((p + Vec2::splat(HALF)) / STEP_M).round().as_ivec2();
            let span = (radius / STEP_M).ceil() as i32;
            for row in (at.y - span).max(0)..=(at.y + span).min(CELLS as i32) {
                for col in (at.x - span).max(0)..=(at.x + span).min(CELLS as i32) {
                    let q = Vec2::new(col as f32, row as f32) * STEP_M - Vec2::splat(HALF);
                    let weight = 1. - smooth(0.35, radius, p.distance(q));
                    let v = &mut values[row as usize * (CELLS + 1) + col as usize][channel];
                    *v = v.max(weight);
                }
            }
        }
    }
    values
}

pub fn spawn_ground(
    cover: &crate::preview_layout::GroundCover,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    ground: &mut Assets<GroundMaterial>,
    assets: &AssetServer,
    patch: &Patch,
) {
    let snow_texture = assets
        .load_builder()
        .with_settings(|s: &mut bevy::image::ImageLoaderSettings| {
            s.sampler =
                bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
                    address_mode_u: bevy::image::ImageAddressMode::Repeat,
                    address_mode_v: bevy::image::ImageAddressMode::Repeat,
                    ..bevy::image::ImageSamplerDescriptor::linear()
                });
        })
        .load("forest/claude/texturen/schnee_basecolor.png");
    let ground_mat = ground.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color_texture: Some(images.add(bake_earth_texture())),
            reflectance: 0.16,
            ..default()
        },
        extension: GroundDetail {
            detail: images.add(detail_array()),
        },
    });
    let snow_mat = materials.add(StandardMaterial {
        base_color_texture: Some(snow_texture),
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Mask(0.5),
        perceptual_roughness: 0.89,
        metallic: 0.0,
        reflectance: 0.20,
        ..default()
    });
    let lake_mat = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        base_color: Color::WHITE,
        perceptual_roughness: 0.28,
        metallic: 0.05,
        reflectance: 0.42,
        ..default()
    });
    let stride = CELLS + 1;
    let mut field = Vec::with_capacity(stride * stride);
    for iz in 0..=CELLS {
        for ix in 0..=CELLS {
            let x = -HALF + ix as f32 * STEP_M;
            let z = -HALF + iz as f32 * STEP_M;
            field.push(Sample {
                p: Vec3::new(x, patch.height(x, z), z),
                water: patch.water_height(x, z),
            });
        }
    }
    // Overlap tile edges in the cache rather than querying heights twice.
    // Central differences give continuous, world-space vertex normals.
    let habitat = habitat_mask(cover);
    let banks = shore_material::ShoreField::new(patch, &field);
    let mut global_normals = Vec::with_capacity(field.len());
    let mut global_palette = Vec::with_capacity(field.len());
    for iz in 0..=CELLS {
        for ix in 0..=CELLS {
            let k = iz * stride + ix;
            let s = field[k];
            let left = if ix == 0 {
                patch.height(s.p.x - STEP_M, s.p.z)
            } else {
                field[k - 1].p.y
            };
            let right = if ix == CELLS {
                patch.height(s.p.x + STEP_M, s.p.z)
            } else {
                field[k + 1].p.y
            };
            let back = if iz == 0 {
                patch.height(s.p.x, s.p.z - STEP_M)
            } else {
                field[k - stride].p.y
            };
            let front = if iz == CELLS {
                patch.height(s.p.x, s.p.z + STEP_M)
            } else {
                field[k + stride].p.y
            };
            let normal = Vec3::new(
                (left - right) / (2.0 * STEP_M),
                1.0,
                (back - front) / (2.0 * STEP_M),
            )
            .normalize();
            global_normals.push(normal.to_array());
            let shoreline = s.water.is_some()
                || (ix > 0 && field[k - 1].water.is_some())
                || (ix < CELLS && field[k + 1].water.is_some())
                || (iz > 0 && field[k - stride].water.is_some())
                || (iz < CELLS && field[k + stride].water.is_some());
            let mut palette = earth_palette(s.p.x, s.p.z, normal, shoreline);
            palette.winter[3] = bank_snow_mask(s, normal);
            global_palette.push(palette);
        }
    }
    let mut water_tiles = 0;
    let mut water_triangles = 0;
    let n = STEPS + 1;
    for tz in 0..TILES {
        for tx in 0..TILES {
            let first = tz * STEPS * stride + tx * STEPS;
            let last = (tz + 1) * STEPS * stride + (tx + 1) * STEPS;
            let min = Vec2::new(field[first].p.x, field[first].p.z);
            let max = Vec2::new(field[last].p.x, field[last].p.z);
            let mut positions = Vec::with_capacity(n * n);
            let mut normals = Vec::with_capacity(n * n);
            let mut uv = Vec::with_capacity(n * n);
            let mut palette = Vec::with_capacity(n * n);
            let mut coverage = Vec::with_capacity(n * n);
            let mut earth_colour = Vec::with_capacity(n * n);
            let mut indices = Vec::with_capacity(STEPS * STEPS * 6);
            for dz in 0..=STEPS {
                for dx in 0..=STEPS {
                    let k = first + dz * stride + dx;
                    let p = field[k].p;
                    positions.push(p.to_array());
                    normals.push(global_normals[k]);
                    uv.push([p.x * 0.25, p.z * 0.25]);
                    palette.push(global_palette[k]);
                    earth_colour.push(banks.weights(k));
                    coverage.push(habitat[k]);
                }
            }
            let mut water_positions = Vec::new();
            let mut water_palette = Vec::new();
            let mut water_indices = Vec::new();
            for dz in 0..STEPS {
                for dx in 0..STEPS {
                    let a = (dz * n + dx) as u32;
                    let b = a + 1;
                    let c = a + n as u32;
                    let d = c + 1;
                    indices.extend([a, c, b, b, c, d]);
                    let q = first + dz * stride + dx;
                    for tri in [
                        [field[q], field[q + stride], field[q + 1]],
                        [field[q + 1], field[q + stride], field[q + stride + 1]],
                    ] {
                        let poly = clipped_water_triangle(tri);
                        if poly.len() < 3 {
                            continue;
                        }
                        let base = water_positions.len() as u32;
                        for p in &poly {
                            water_positions.push(p.to_array());
                            let depth = p.y - WATER_BIAS - patch.height(p.x, p.z);
                            water_palette.push(lake_palette(p.x, p.z, depth));
                        }
                        for i in 1..poly.len() - 1 {
                            water_indices.extend([base, base + i as u32, base + i as u32 + 1]);
                        }
                    }
                }
            }
            let base_uv = positions.iter().map(|p| earth_uv(p[0], p[2])).collect();
            let earth_handle = meshes.add(
                mesh(
                    positions.clone(),
                    normals.clone(),
                    base_uv,
                    earth_colour,
                    indices.clone(),
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, coverage),
            );
            // Earth is a separate immutable mesh, no GroundMesh/Frost cache.
            commands.spawn((
                Name::new("ForestSurfaceV1 fixed earth tile"),
                Mesh3d(earth_handle),
                MeshMaterial3d(ground_mat.clone()),
                Transform::IDENTITY,
            ));
            let frost: Vec<_> = palette
                .iter()
                .map(|p| VisualFrost::new(frost_byte(patch, p.xy)))
                .collect();
            let shell = SnowShell {
                positions,
                normals: normals.clone(),
            };
            let snow_positions = shell.positions(&frost);
            let snow_colours = palette
                .iter()
                .zip(&frost)
                .map(|(p, f)| snow_colour(*p, f.uploaded))
                .collect();
            let visible = frost.iter().any(|f| f.uploaded != 0);
            let snow_handle = meshes.add(mesh(snow_positions, normals, uv, snow_colours, indices));
            // Alpha masking is also used in depth rendering, so cleared
            // portions never sit as coplanar opaque faces on the earth.
            commands.spawn((
                Name::new("ForestSurfaceV1 opaque snow shell"),
                Mesh3d(snow_handle.clone()),
                MeshMaterial3d(snow_mat.clone()),
                Transform::IDENTITY,
                if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                NotShadowCaster,
                build_cache(patch, palette, snow_handle, min, max, Some(shell)),
            ));
            if !water_positions.is_empty() {
                water_tiles += 1;
                water_triangles += water_indices.len() / 3;
                let water_uv = water_positions
                    .iter()
                    .map(|p| [p[0] * 0.1, p[2] * 0.1])
                    .collect();
                let colour = colours(patch, &water_palette);
                let normals = water_positions
                    .iter()
                    .map(|p| {
                        Vec3::new(p[0] / 2000.0, 1.0, p[2] / 2000.0)
                            .normalize()
                            .to_array()
                    })
                    .collect();
                let handle = meshes.add(mesh(
                    water_positions,
                    normals,
                    water_uv,
                    colour,
                    water_indices,
                ));
                commands.spawn((
                    Name::new("ForestSurfaceV1 · lake frost tile"),
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(lake_mat.clone()),
                    Transform::IDENTITY,
                    NotShadowCaster,
                    build_cache(patch, water_palette, handle, min, max, None),
                ));
            }
        }
    }
    info!(
        "FOREST_GROUND_READY earth_tiles={} earth_triangles={} lake_tiles={} lake_triangles={} step_m={STEP_M:.2} snow_tiles={} snow_depth_m={SNOW_DEPTH_M:.2}",
        TILES * TILES,
        CELLS * CELLS * 2,
        water_tiles,
        water_triangles,
        TILES * TILES
    );
}

/// Globally anchored cell IDs are independent of tile seams/camera.
type MicroKey = (usize, usize);
fn key_origin(key: MicroKey) -> Vec2 {
    Vec2::new(-HALF + key.0 as f32 * STEP_M, -HALF + key.1 as f32 * STEP_M)
}
fn micro_xy(key: MicroKey, ix: usize, iz: usize) -> Vec2 {
    // At a shared edge add the exact integer cell coordinate before scaling.
    Vec2::new(
        -HALF + (key.0 as f32 + ix as f32 / MICRO_STEPS as f32) * STEP_M,
        -HALF + (key.1 as f32 + iz as f32 / MICRO_STEPS as f32) * STEP_M,
    )
}
fn micro_candidates(bounds: (Vec2, Vec2)) -> impl Iterator<Item = MicroKey> {
    let (min, max) = bounds;
    let lo = (min - Vec2::splat(MICRO_PAD) + Vec2::splat(HALF)) / STEP_M;
    let hi = (max + Vec2::splat(MICRO_PAD) + Vec2::splat(HALF)) / STEP_M;
    let clamp = |n: f32| n.floor().clamp(0., (CELLS - 1) as f32) as usize;
    let (x0, x1, z0, z1) = (clamp(lo.x), clamp(hi.x), clamp(lo.y), clamp(hi.y));
    (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| (x, z)))
}
fn tile_local(key: MicroKey, min: Vec2) -> Option<usize> {
    let origin = key_origin(key);
    let rel = ((origin - min) / STEP_M).round().as_ivec2();
    if rel.x >= 0 && rel.y >= 0 && rel.x < STEPS as i32 && rel.y < STEPS as i32 {
        Some(rel.y as usize * STEPS + rel.x as usize)
    } else {
        None
    }
}
fn corners_for(local: usize) -> [usize; 4] {
    let a = (local / STEPS) * (STEPS + 1) + local % STEPS;
    [a, a + 1, a + STEPS + 1, a + STEPS + 2]
}
fn coarse_shell_indices(refined: &BTreeSet<usize>) -> Vec<u32> {
    let mut indices = Vec::with_capacity((STEPS * STEPS - refined.len()) * 6);
    for local in 0..STEPS * STEPS {
        if !refined.contains(&local) {
            let [a, b, c, d] = corners_for(local).map(|i| i as u32);
            indices.extend([a, c, b, b, c, d]);
        }
    }
    indices
}
fn micro_indices() -> Vec<u32> {
    let mut indices = Vec::with_capacity(MICRO_STEPS * MICRO_STEPS * 6);
    for iz in 0..MICRO_STEPS {
        for ix in 0..MICRO_STEPS {
            let a = (iz * MICRO_SIDE + ix) as u32;
            let b = a + 1;
            let c = a + MICRO_SIDE as u32;
            let d = c + 1;
            indices.extend([a, c, b, b, c, d]);
        }
    }
    indices
}
/// We interpolate exactly the existing coarse triangle (its b-c diagonal),
/// not a second height-field. A zero-thickness sample is on the rendered earth.
fn micro_weights(ix: usize, iz: usize) -> [f32; 4] {
    let u = ix as f32 / MICRO_STEPS as f32;
    let v = iz as f32 / MICRO_STEPS as f32;
    if ix + iz <= MICRO_STEPS {
        [1. - u - v, u, v, 0.]
    } else {
        [0., 1. - v, 1. - u, u + v - 1.]
    }
}
#[derive(Clone, Copy)]
struct MicroCorner {
    base: Vec3,
    normal: Vec3,
    winter: Vec4,
}
fn weighted_vec3(values: [Vec3; 4], w: [f32; 4]) -> Vec3 {
    values.into_iter().zip(w).map(|(v, w)| v * w).sum()
}
fn weighted_vec4(values: [Vec4; 4], w: [f32; 4]) -> Vec4 {
    values.into_iter().zip(w).map(|(v, w)| v * w).sum()
}
#[derive(Clone, Copy)]
struct MicroVertex {
    position: [f32; 3],
    normal: [f32; 3],
    colour: Rgba,
}
/// On an edge meeting an unrefined neighbor match the coarse triangle
/// exactly, including its binary alpha-mask interpolation. A common micro
/// edge uses canonical fine samples instead. Both paths remain opaque masked.
fn micro_vertex(
    corners: &[MicroCorner; 4],
    coarse: &[VisualFrost; 4],
    frost: u8,
    coarse_edges: [bool; 4], // left, right, back, front
    ix: usize,
    iz: usize,
) -> MicroVertex {
    let w = micro_weights(ix, iz);
    let normal = weighted_vec3(corners.map(|c| c.normal), w).normalize_or_zero();
    let at_coarse_edge = (ix == 0 && coarse_edges[0])
        || (ix == MICRO_STEPS && coarse_edges[1])
        || (iz == 0 && coarse_edges[2])
        || (iz == MICRO_STEPS && coarse_edges[3]);
    let (position, colour) = if at_coarse_edge {
        let displaced = std::array::from_fn(|i| {
            corners[i].base + corners[i].normal * (SNOW_DEPTH_M * coarse[i].uploaded as f32 / 255.)
        });
        let colors = std::array::from_fn(|i| {
            corners[i].winter.with_w(if coarse[i].uploaded == 0 {
                0.
            } else {
                corners[i].winter.w
            })
        });
        (weighted_vec3(displaced, w), weighted_vec4(colors, w))
    } else {
        let base = weighted_vec3(corners.map(|c| c.base), w);
        let mut color = weighted_vec4(corners.map(|c| c.winter), w);
        if frost == 0 {
            color.w = 0.;
        }
        (base + normal * (SNOW_DEPTH_M * frost as f32 / 255.), color)
    };
    MicroVertex {
        position: position.to_array(),
        normal: normal.to_array(),
        colour: colour.to_array(),
    }
}

fn contour_chart(patch: &Patch) -> ContourChart {
    ContourChart {
        up: patch.up,
        east: patch.east,
        south: patch.south,
        radius: patch.mask.radius_m(),
    }
}
fn contour_weights(key: MicroKey, point: Vec2) -> [f32; 4] {
    let q = ((point - key_origin(key)) / STEP_M).clamp(Vec2::ZERO, Vec2::ONE);
    if q.x + q.y <= 1. {
        [1. - q.x - q.y, q.x, q.y, 0.]
    } else {
        [0., 1. - q.y, 1. - q.x, q.x + q.y - 1.]
    }
}
fn contour_support(
    key: MicroKey,
    corners: &[MicroCorner; 4],
    coarse: &[VisualFrost; 4],
    edges: [bool; 4],
) -> ContourSupport {
    ContourSupport {
        min: key_origin(key).as_dvec2(),
        side: STEP_M as f64,
        corners: std::array::from_fn(|i| ContourCorner {
            base: corners[i].base,
            normal: corners[i].normal,
            colour: corners[i].winter,
            coarse_top: Vec3::from_array(snow_position(
                corners[i].base.to_array(),
                corners[i].normal.to_array(),
                coarse[i].uploaded,
            )),
        }),
        coarse_edges: edges,
        nominal_depth: SNOW_DEPTH_M,
    }
}
// The contour helper deliberately emits opaque vertex colour. Preserve the
// existing hydrostatic lakebed/shore mask from the exact same fixed triangle;
// otherwise a refined submerged earth quad would become an opaque white cap.
fn restore_contour_alpha(key: MicroKey, corners: &[MicroCorner; 4], mesh: &mut ContourMesh) {
    for (colour, uv) in mesh.colours.iter_mut().zip(&mesh.uv) {
        let w = contour_weights(key, Vec2::from_array(*uv) * 4.);
        colour[3] = weighted_vec4(corners.map(|c| c.winter), w).w.clamp(0., 1.);
    }
}
// Smooth *height* in still-covered polygons, never their certified-clear
// footprint. Low canonical cells influence nearby opaque tops only; exact
// zero polygons remain omitted. This replaces the helper's vertical 15cm
// skirts by a short continuous bevel with matching cross-cell depth.
const BEVEL_WIDTH: f32 = SNOW_DEPTH_M;
const BEVEL_MAX_EDGE: f32 = 0.045;
struct BevelCell {
    quad: [Vec2; 4],
    depth: f32,
}
#[derive(Default)]
struct BevelField {
    cells: Vec<BevelCell>,
    bins: BTreeMap<(i32, i32), Vec<usize>>,
    // One point field for every refined triangle, including shared edges.
    shown: BTreeMap<FrostCell, u8>,
}
fn bevel_bin(p: Vec2) -> (i32, i32) {
    let q = (p / BEVEL_WIDTH).floor().as_ivec2();
    (q.x, q.y)
}
fn quad_distance(p: Vec2, q: &[Vec2; 4]) -> f32 {
    let mut positive = true;
    let mut negative = true;
    let mut distance = f32::INFINITY;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let d = b - a;
        let side = d.perp_dot(p - a);
        positive &= side >= -1e-8;
        negative &= side <= 1e-8;
        let t = ((p - a).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.);
        distance = distance.min(p.distance(a + d * t));
    }
    if positive || negative { 0. } else { distance }
}
impl BevelField {
    fn new(patch: &Patch, cells: &BTreeMap<MicroKey, MicroSnow>) -> Self {
        let mut shown = BTreeMap::<FrostCell, u8>::new();
        for cell in cells.values() {
            for (&id, state) in &cell.frost {
                let v = state.uploaded.max(patch.mask.frost_cell(id).unwrap_or(255));
                shown
                    .entry(id)
                    .and_modify(|old| *old = (*old).min(v))
                    .or_insert(v);
            }
        }
        let chart = contour_chart(patch);
        let n = patch.mask.face_resolution();
        let uv = |x: u32| -1. + 2. * x as f64 / n as f64;
        let mut result = Self::default();
        for (&id, &depth) in &shown {
            if depth == 255 {
                continue;
            }
            // A uniform interior low cell has no boundary needing a bevel.
            // Face edges stay included so cube seam samples share one field.
            let interior = id.x > 0
                && id.y > 0
                && id.x + 1 < n
                && id.y + 1 < n
                && [
                    (id.x - 1, id.y),
                    (id.x + 1, id.y),
                    (id.x, id.y - 1),
                    (id.x, id.y + 1),
                ]
                .into_iter()
                .all(|(x, y)| {
                    shown.get(&FrostCell {
                        face: id.face,
                        x,
                        y,
                    }) == Some(&depth)
                });
            if interior {
                continue;
            }
            let quad = [
                (id.x, id.y),
                (id.x + 1, id.y),
                (id.x + 1, id.y + 1),
                (id.x, id.y + 1),
            ]
            .map(|(x, y)| {
                let d = id.face.direction(uv(x), uv(y));
                let f = chart.radius / d.dot(chart.up);
                Vec2::new(
                    (d.dot(chart.east) * f) as f32,
                    (d.dot(chart.south) * f) as f32,
                )
            });
            let lo = quad
                .iter()
                .fold(Vec2::splat(f32::INFINITY), |a, &p| a.min(p))
                - Vec2::splat(BEVEL_WIDTH);
            let hi = quad
                .iter()
                .fold(Vec2::splat(f32::NEG_INFINITY), |a, &p| a.max(p))
                + Vec2::splat(BEVEL_WIDTH);
            let (x0, y0) = bevel_bin(lo);
            let (x1, y1) = bevel_bin(hi);
            let i = result.cells.len();
            result.cells.push(BevelCell {
                quad,
                depth: depth as f32 / 255.,
            });
            for y in y0..=y1 {
                for x in x0..=x1 {
                    result.bins.entry((x, y)).or_default().push(i);
                }
            }
        }
        result.shown = shown;
        result
    }
    fn point_height(&self, patch: &Patch, p: Vec2) -> f32 {
        let d = patch.direction(p.x, p.y);
        let nominal = patch.mask.cell_at(d).map_or(255, |id| {
            self.shown
                .get(&id)
                .copied()
                .unwrap_or_else(|| patch.mask.frost_cell(id).unwrap_or(255))
        }) as f32
            / 255.;
        self.height(p, nominal)
    }
    fn height(&self, p: Vec2, nominal: f32) -> f32 {
        let mut height = nominal;
        for &i in self.bins.get(&bevel_bin(p)).into_iter().flatten() {
            let c = &self.cells[i];
            if c.depth >= height {
                continue;
            }
            let d = quad_distance(p, &c.quad);
            let t = smooth(0., BEVEL_WIDTH, d);
            height = height.min(c.depth + (1. - c.depth) * t);
        }
        height
    }
}
// Two-pass exact contour publication. Independent longest-edge refinement is
// deliberately only a *density* decision: all resulting polygon edges are
// subsequently conformed against every collinear emitted point, so one side
// cannot sample a nonlinear shell height while its neighbour spans the chord.
const CONFORM_BIN: f32 = 0.05;
const CONFORM_MAX_LEAVES: usize = 65_536;
const CONFORM_MAX_PROBES: usize = 8_000_000;
type EdgeKey = (usize, usize, usize); // axis, global grid line, segment
#[derive(Default)]
struct ContourBorders(BTreeMap<EdgeKey, Vec<Vec2>>);
struct ContourPlan {
    metadata: ContourMesh,
    leaves: Vec<[Vec2; 3]>,
}
fn contour_bin(p: Vec2) -> (i32, i32) {
    let q = (p / CONFORM_BIN).floor().as_ivec2();
    (q.x, q.y)
}
fn point_key(p: Vec2) -> (u32, u32) {
    // Both signs of zero denote the identical chart location.
    let bits = |v: f32| if v == 0. { 0 } else { v.to_bits() };
    (bits(p.x), bits(p.y))
}
fn orient(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    (b.as_dvec2() - a.as_dvec2()).perp_dot(c.as_dvec2() - a.as_dvec2())
}
fn support_borders(key: MicroKey, p: Vec2) -> impl Iterator<Item = EdgeKey> {
    let q = p - key_origin(key);
    [
        (q.x.abs() < 1e-5, (0, key.0, key.1)),
        ((q.x - STEP_M).abs() < 1e-5, (0, key.0 + 1, key.1)),
        (q.y.abs() < 1e-5, (1, key.1, key.0)),
        ((q.y - STEP_M).abs() < 1e-5, (1, key.1 + 1, key.0)),
    ]
    .into_iter()
    .filter_map(|(on, edge)| on.then_some(edge))
}
impl ContourBorders {
    fn include(&mut self, key: MicroKey, plan: &ContourPlan) {
        for p in plan.leaves.iter().flatten().copied() {
            for edge in support_borders(key, p) {
                self.0.entry(edge).or_default().push(p);
            }
        }
    }
    fn dedup(&mut self) {
        for points in self.0.values_mut() {
            points.sort_unstable_by_key(|&p| point_key(p));
            points.dedup_by_key(|p| point_key(*p));
        }
    }
    fn for_cell(&self, key: MicroKey) -> impl Iterator<Item = Vec2> + '_ {
        [
            (0, key.0, key.1),
            (0, key.0 + 1, key.1),
            (1, key.1, key.0),
            (1, key.1 + 1, key.0),
        ]
        .into_iter()
        .flat_map(|edge| self.0.get(&edge).into_iter().flatten().copied())
    }
}
fn plan_contour(
    cell: &MicroSnow,
    field: &BevelField,
    geometry: ContourMesh,
) -> Result<ContourPlan, ContourError> {
    let mut leaves = Vec::new();
    let min = key_origin(cell.key);
    let max = min + Vec2::splat(STEP_M);
    let xy = |i: u32| {
        let mut p = Vec2::from_array(geometry.uv[i as usize]) * 4.;
        // Projective clipping can leave a tiny nonzero F64 residue at the
        // chart origin before UV conversion. Snap only the support-plane
        // quantization envelope to its exact, globally shared grid line.
        for axis in 0..2 {
            let eps = (p[axis].abs() * f32::EPSILON * 2.).max(2e-7);
            if (p[axis] - min[axis]).abs() <= eps {
                p[axis] = min[axis];
            }
            if (p[axis] - max[axis]).abs() <= eps {
                p[axis] = max[axis];
            }
        }
        p
    };
    let surface_normal = |p: Vec2| {
        weighted_vec3(cell.corners.map(|c| c.normal), contour_weights(cell.key, p))
            .normalize_or_zero()
    };
    let influenced = |points: [Vec2; 3]| {
        let lo = points
            .iter()
            .fold(Vec2::splat(f32::INFINITY), |a, &p| a.min(p));
        let hi = points
            .iter()
            .fold(Vec2::splat(f32::NEG_INFINITY), |a, &p| a.max(p));
        let (x0, y0) = bevel_bin(lo);
        let (x1, y1) = bevel_bin(hi);
        (y0..=y1).any(|y| (x0..=x1).any(|x| field.bins.contains_key(&(x, y))))
    };
    for tri in geometry.indices.chunks_exact(3) {
        let ps = [xy(tri[0]), xy(tri[1]), xy(tri[2])];
        // Drop the exact helper's perpendicular skirts only; retain all
        // nonzero top polygons, including very small clipped triangles.
        if tri.iter().any(|&i| {
            Vec3::from_array(geometry.normals[i as usize]).dot(surface_normal(xy(i))) < 0.7
        }) {
            continue;
        }
        let mut stack = vec![(ps, 0u8)];
        while let Some((p, level)) = stack.pop() {
            if leaves.len() + stack.len() >= CONFORM_MAX_LEAVES {
                return Err(ContourError::WorkLimit);
            }
            // F32 UV conversion can collapse a zero-area polygon at a chart
            // seam. Do not publish degenerate triangles.
            if orient(p[0], p[1], p[2]).abs() < 1e-12 {
                continue;
            }
            let lengths = [
                p[0].distance_squared(p[1]),
                p[1].distance_squared(p[2]),
                p[2].distance_squared(p[0]),
            ];
            let j = (0..3)
                .max_by(|&a, &b| lengths[a].total_cmp(&lengths[b]))
                .unwrap();
            if lengths[j] <= BEVEL_MAX_EDGE * BEVEL_MAX_EDGE || level >= 14 || !influenced(p) {
                leaves.push(p);
                continue;
            }
            let (a, b, c) = (j, (j + 1) % 3, (j + 2) % 3);
            let m = (p[a] + p[b]) * 0.5;
            if m == p[a] || m == p[b] {
                leaves.push(p);
                continue;
            }
            stack.push(([p[a], m, p[c]], level + 1));
            stack.push(([m, p[b], p[c]], level + 1));
        }
    }
    Ok(ContourPlan {
        metadata: ContourMesh {
            clear_planar_m2: geometry.clear_planar_m2,
            covered_planar_m2: geometry.covered_planar_m2,
            scanned_cells: geometry.scanned_cells,
            rectangles: geometry.rectangles,
            ..Default::default()
        },
        leaves,
    })
}
#[derive(Default)]
struct ConformIndex {
    bins: BTreeMap<(i32, i32), Vec<Vec2>>,
}
impl ConformIndex {
    fn new(points: impl Iterator<Item = Vec2>) -> Self {
        let mut result = Self::default();
        let mut unique = BTreeSet::new();
        for p in points {
            if unique.insert(point_key(p)) {
                result.bins.entry(contour_bin(p)).or_default().push(p);
            }
        }
        result
    }
    // Use F64 segment projection. The scale-adaptive tolerance accounts for
    // F32 UV quantization of exact projective cell boundaries and dyadic
    // midpoints, not a visual-width expansion. Return the original shared
    // point, never a separately projected/rounded copy on each side.
    fn edge_points(&self, a: Vec2, b: Vec2, probes: &mut usize) -> Result<Vec<Vec2>, ContourError> {
        let d = b.as_dvec2() - a.as_dvec2();
        let len = d.length();
        if len <= 1e-10 {
            return Ok(vec![a]);
        }
        let eps = (a.abs().max(b.abs()).max_element() * f32::EPSILON * 2.).max(2e-7) as f64;
        let lo = a.min(b) - Vec2::splat(eps as f32);
        let hi = a.max(b) + Vec2::splat(eps as f32);
        let (x0, y0) = contour_bin(lo);
        let (x1, y1) = contour_bin(hi);
        let mut on = vec![(0., a)];
        for y in y0..=y1 {
            for x in x0..=x1 {
                for &p in self.bins.get(&(x, y)).into_iter().flatten() {
                    *probes += 1;
                    if *probes > CONFORM_MAX_PROBES {
                        return Err(ContourError::WorkLimit);
                    }
                    if p == a || p == b {
                        continue;
                    }
                    let from = p.as_dvec2() - a.as_dvec2();
                    let t = from.dot(d) / (len * len);
                    // Exclude points in the endpoint quantization envelope;
                    // their exact endpoint is already shared and prevents
                    // nearly coincident fan slivers.
                    if t * len > eps && (1. - t) * len > eps && d.perp_dot(from).abs() <= eps * len
                    {
                        on.push((t, p));
                    }
                }
            }
        }
        on.sort_unstable_by(|(a, pa), (b, pb)| {
            a.total_cmp(b)
                .then_with(|| point_key(*pa).cmp(&point_key(*pb)))
        });
        Ok(on.into_iter().map(|(_, p)| p).collect())
    }
}
fn bevel_contour(
    cell: &MicroSnow,
    patch: &Patch,
    field: &BevelField,
    plan: ContourPlan,
    borders: &ContourBorders,
) -> Result<ContourMesh, ContourError> {
    let ContourPlan {
        metadata: mut out,
        leaves,
    } = plan;
    if leaves.is_empty() {
        return Ok(out);
    }
    let index = ConformIndex::new(
        leaves
            .iter()
            .flatten()
            .copied()
            .chain(borders.for_cell(cell.key)),
    );
    let min = key_origin(cell.key);
    let max = min + Vec2::splat(STEP_M);
    let surface_normal = |p: Vec2| {
        weighted_vec3(cell.corners.map(|c| c.normal), contour_weights(cell.key, p))
            .normalize_or_zero()
    };
    let coarse_edge = |p: Vec2| {
        let q = p - min;
        (cell.edges[0] && q.x.abs() < 1e-5)
            || (cell.edges[1] && (q.x - STEP_M).abs() < 1e-5)
            || (cell.edges[2] && q.y.abs() < 1e-5)
            || (cell.edges[3] && (q.y - STEP_M).abs() < 1e-5)
    };
    let position_at = |p: Vec2| {
        let p = p.clamp(min, max);
        let w = contour_weights(cell.key, p);
        if coarse_edge(p) {
            weighted_vec3(
                std::array::from_fn(|j| {
                    cell.corners[j].base
                        + cell.corners[j].normal
                            * (SNOW_DEPTH_M * cell.coarse[j].uploaded as f32 / 255.)
                }),
                w,
            )
        } else {
            let base = weighted_vec3(cell.corners.map(|c| c.base), w);
            base + surface_normal(p) * (SNOW_DEPTH_M * field.point_height(patch, p))
        }
    };
    let lighting_normal = |p: Vec2| {
        let base = surface_normal(p);
        if coarse_edge(p) {
            return base;
        }
        // Snow diffuses directional light strongly. Shade the unchanged,
        // exact opaque shell with a wider point-height derivative on the
        // *shared* canonical field, not the steep individual bevel faces.
        // This is only a cosmetic normal: position_at and the covered/clear
        // topology are untouched. Sampling on both sides of a refined seam
        // gives identical gradients instead of a one-sided tile derivative.
        let e = 0.018;
        let dh = |axis: Vec2| {
            SNOW_DEPTH_M
                * (field.point_height(patch, p + axis * e)
                    - field.point_height(patch, p - axis * e))
                / (2. * e)
        };
        let gradient = Vec3::new(dh(Vec2::X), 0., dh(Vec2::Y));
        let tangent = gradient - base * gradient.dot(base);
        // Fade only the shading gradient into the unrefined coarse border,
        // where the actual vertex normal must match the untouched shell.
        let q = p - min;
        let distances = [q.x, STEP_M - q.x, q.y, STEP_M - q.y];
        let mut fade = 1f32;
        for (is_coarse, distance) in cell.edges.into_iter().zip(distances) {
            if is_coarse {
                fade = fade.min(smooth(0., 0.035, distance));
            }
        }
        // Limit the lighting tilt to atan(.30) = 16.7 degrees relative to
        // the earth normal while retaining relief. This avoids near-black
        // shoulders and thin specular facets at a 15 cm deep tiny contour.
        let tilt = (tangent * (0.38 * fade)).clamp_length_max(0.30);
        let n = (base - tilt).normalize_or_zero();
        if n.is_finite() && n != Vec3::ZERO {
            n
        } else {
            base
        }
    };
    // Weld identical chart positions inside a cell: one exact height,
    // position, and smooth lighting normal shared by every incident face.
    let mut vertices = BTreeMap::<(u32, u32), u32>::new();
    let mut emit = |points: [Vec2; 3]| -> Result<(), ContourError> {
        if orient(points[0], points[1], points[2]).abs() < 1e-12 {
            return Ok(());
        }
        if out.indices.len() > 786_429 {
            return Err(ContourError::WorkLimit);
        }
        for p in points {
            let k = point_key(p);
            let id = if let Some(&v) = vertices.get(&k) {
                v
            } else {
                if out.positions.len() >= 262_144 {
                    return Err(ContourError::WorkLimit);
                }
                let v = out.positions.len() as u32;
                let w = contour_weights(cell.key, p);
                out.positions.push(position_at(p).to_array());
                out.normals.push(lighting_normal(p).to_array());
                out.colours
                    .push(weighted_vec4(cell.corners.map(|c| c.winter), w).to_array());
                out.uv.push((p * 0.25).to_array());
                vertices.insert(k, v);
                v
            };
            out.indices.push(id);
        }
        Ok(())
    };
    let mut probes = 0;
    for tri in leaves {
        let mut boundary = Vec::new();
        for i in 0..3 {
            boundary.extend(index.edge_points(tri[i], tri[(i + 1) % 3], &mut probes)?);
        }
        if boundary.len() == 3 {
            emit(tri)?;
            continue;
        }
        // Fan to an interior point, preserving every shared boundary segment
        // and original triangle winding/footprint. No new clear polygon.
        let center = (tri[0] + tri[1] + tri[2]) / 3.;
        for i in 0..boundary.len() {
            let p = [center, boundary[i], boundary[(i + 1) % boundary.len()]];
            if orient(p[0], p[1], p[2]) * orient(tri[0], tri[1], tri[2]) > 0. {
                emit(p)?;
            }
        }
    }
    Ok(out)
}

struct MicroSnow {
    key: MicroKey,
    corners: [MicroCorner; 4],
    coarse: [VisualFrost; 4],
    // Exact visual samples, keyed by the same cube-cell identity as the
    // authoritative scalar. Neighbor margins share IDs, not resampled grid
    // vertex estimates. These bytes cannot confer economic progress.
    frost: BTreeMap<FrostCell, VisualFrost>,
    uniform_target: Option<u8>,
    edges: [bool; 4],
    material: Handle<StandardMaterial>,
    rendered: Option<(Entity, Handle<Mesh>)>,
    published: bool,
    animating: bool,
    dirty: bool,
}
impl MicroSnow {
    fn new(
        key: MicroKey,
        local: usize,
        ground: &GroundMesh,
        patch: &Patch,
        material: Handle<StandardMaterial>,
        force_guard: bool,
    ) -> Option<Self> {
        let shell = ground.shell.as_ref()?;
        let ids = corners_for(local);
        let corners = ids.map(|i| MicroCorner {
            base: Vec3::from_array(shell.positions[i]),
            normal: Vec3::from_array(shell.normals[i]),
            winter: Vec4::from_array(ground.palette[i].winter),
        });
        let coarse = ids.map(|i| ground.frost[i]);
        let mut cell = Self {
            key,
            corners,
            coarse,
            frost: BTreeMap::new(),
            uniform_target: None,
            edges: [false; 4],
            material,
            rendered: None,
            published: false,
            animating: false,
            dirty: true,
        };
        if cell.refresh_exact(patch).is_err() {
            return None;
        }
        // Exact cell scan (including the conservative one-cell margin), not
        // sampled corners: even a tiny cleared patch between old grid vertices
        // creates a contour. A compatible uniform guard may also be retained.
        if !force_guard
            && cell
                .uniform_target
                .is_some_and(|first| cell.coarse.iter().all(|v| v.target == first))
        {
            return None;
        }
        Some(cell)
    }
    fn refresh_exact(&mut self, patch: &Patch) -> Result<(), ContourError> {
        let chart = contour_chart(patch);
        let support = contour_support(self.key, &self.corners, &self.coarse, [false; 4]);
        let key = self.key;
        let coarse = self.coarse;
        let frost = &mut self.frost;
        let mut animating = false;
        let mut first = None;
        let mut uniform = true;
        // The helper enumerates exact canonical cells once; its returned
        // provisional mesh is discarded. Actual publication uses current depth
        // and real coarse-edge compatibility below.
        build_micro_contour(&patch.mask, chart, &support, |id, canonical| {
            if let Some(old) = first {
                uniform &= old == canonical;
            } else {
                first = Some(canonical);
            }
            // Fully frozen is represented by omission, just like authority.
            if canonical == 255 && !frost.contains_key(&id) {
                return canonical;
            }
            let state = frost.entry(id).or_insert_with(|| {
                let p = patch.mask.cell_direction(id).unwrap();
                let denom = p.dot(chart.up);
                let xy = Vec2::new(
                    (p.dot(chart.east) * chart.radius / denom) as f32,
                    (p.dot(chart.south) * chart.radius / denom) as f32,
                );
                let w = contour_weights(key, xy);
                let old = coarse
                    .iter()
                    .zip(w)
                    .map(|(v, w)| v.visible * w)
                    .sum::<f32>()
                    .max(canonical as f32);
                let mut v = VisualFrost::new(old.round().clamp(0., 255.) as u8);
                v.visible = old;
                v
            });
            state.set_target(canonical);
            if state.visible < canonical as f32 {
                state.visible = canonical as f32;
                state.uploaded = canonical;
            }
            animating |= state.active();
            canonical
        })?;
        self.uniform_target = if uniform { first } else { None };
        self.animating |= animating;
        Ok(())
    }
    fn refresh(&mut self, patch: &Patch) {
        for (i, xy) in [
            micro_xy(self.key, 0, 0),
            micro_xy(self.key, MICRO_STEPS, 0),
            micro_xy(self.key, 0, MICRO_STEPS),
            micro_xy(self.key, MICRO_STEPS, MICRO_STEPS),
        ]
        .into_iter()
        .enumerate()
        {
            self.coarse[i].set_target(frost_byte(patch, xy));
            self.animating |= self.coarse[i].active();
        }
        if let Err(e) = self.refresh_exact(patch) {
            warn!("FOREST_LOCAL_CONTOUR_REFRESH {:?} {:?}", self.key, e);
        }
        self.dirty = true;
    }
    fn advance(&mut self, dt: f32) {
        if !self.animating {
            return;
        }
        self.animating = false;
        for state in self.frost.values_mut().chain(&mut self.coarse) {
            if state.active() {
                self.dirty |= state.advance(dt);
                self.animating |= state.active();
            }
        }
    }
    fn uniform_and_settled(&self) -> bool {
        let Some(first) = self.uniform_target else {
            return false;
        };
        !self.animating
            && self
                .frost
                .values()
                .chain(&self.coarse)
                .all(|v| !v.active() && v.uploaded == first)
    }
    fn prepare(&self, patch: &Patch, field: &BevelField) -> Result<ContourPlan, ContourError> {
        let chart = contour_chart(patch);
        let support = contour_support(self.key, &self.corners, &self.coarse, self.edges);
        let mut geometry = build_micro_contour(&patch.mask, chart, &support, |id, canonical| {
            self.frost
                .get(&id)
                .map_or(255, |v| v.uploaded.max(canonical))
        })?;
        restore_contour_alpha(self.key, &self.corners, &mut geometry);
        plan_contour(self, field, geometry)
    }
    #[cfg(test)]
    fn build(&self, patch: &Patch, field: &BevelField) -> Result<ContourMesh, ContourError> {
        let plan = self.prepare(patch, field)?;
        bevel_contour(self, patch, field, plan, &ContourBorders::default())
    }
    fn publish(
        &mut self,
        geometry: ContourMesh,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) {
        self.dirty = false;
        self.published = true;
        let ContourMesh {
            positions,
            normals,
            colours,
            uv,
            indices,
            ..
        } = geometry;
        if indices.is_empty() {
            if let Some((entity, handle)) = self.rendered.take() {
                commands.entity(entity).despawn();
                meshes.remove(handle.id());
            }
            return;
        }
        let geometry = mesh(positions, normals, uv, colours, indices);
        if let Some((_entity, handle)) = &self.rendered {
            if let Some(mut target) = meshes.get_mut(handle) {
                *target = geometry;
                return;
            }
        }
        let handle = meshes.add(geometry);
        let entity = commands
            .spawn((
                Name::new("ForestSurfaceV1 local exact canonical snow contour"),
                Mesh3d(handle.clone()),
                MeshMaterial3d(self.material.clone()),
                Transform::IDENTITY,
                NotShadowCaster,
            ))
            .id();
        self.rendered = Some((entity, handle));
    }
}

fn edge_neighbors(key: MicroKey) -> [Option<MicroKey>; 4] {
    [
        key.0.checked_sub(1).map(|x| (x, key.1)),
        (key.0 + 1 < CELLS).then_some((key.0 + 1, key.1)),
        key.1.checked_sub(1).map(|z| (key.0, z)),
        (key.1 + 1 < CELLS).then_some((key.0, key.1 + 1)),
    ]
}
/// Synchronize visual canonical IDs at topology transitions. The minimum
/// visible prior state avoids artificial refreeze; all copies are clamped to
/// their same authoritative target by refresh/build.
fn sync_micro_edges(cells: &mut BTreeMap<MicroKey, MicroSnow>) {
    let keys: BTreeSet<_> = cells.keys().copied().collect();
    for cell in cells.values_mut() {
        let edges =
            edge_neighbors(cell.key).map(|neighbor| neighbor.is_some_and(|k| !keys.contains(&k)));
        if edges != cell.edges {
            cell.edges = edges;
            cell.dirty = true;
        }
    }
    let mut shared = BTreeMap::<FrostCell, VisualFrost>::new();
    for cell in cells.values() {
        for (&id, &state) in &cell.frost {
            shared
                .entry(id)
                .and_modify(|v| {
                    if state.visible < v.visible {
                        *v = state;
                    }
                })
                .or_insert(state);
        }
    }
    for cell in cells.values_mut() {
        for (&id, state) in &mut cell.frost {
            if let Some(v) = shared.get(&id) {
                let visible = v.visible.max(state.target as f32);
                let uploaded = visible.round().clamp(0., 255.) as u8;
                cell.dirty |= state.uploaded != uploaded;
                state.visible = visible;
                state.uploaded = uploaded;
                cell.animating |= state.active();
            }
        }
    }
}
// Build every dirty contour before publishing any topology. A failed seam
// guard leaves the previous complete geometry in place; request missing
// neighbors rather than expose a hole against an unrefined coarse shell.
fn publish_micro_batch(
    update: &mut GroundUpdate,
    patch: &Patch,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) -> bool {
    let dirty = update
        .micro
        .iter()
        .filter(|(_, c)| c.dirty)
        .map(|(&k, _)| k)
        .collect::<Vec<_>>();
    if dirty.is_empty() {
        return true;
    }
    let mut adjacent = BTreeSet::new();
    for key in dirty {
        adjacent.extend(edge_neighbors(key).into_iter().flatten());
    }
    for key in adjacent {
        if let Some(c) = update.micro.get_mut(&key) {
            c.dirty = true;
        }
    }
    let field = BevelField::new(patch, &update.micro);
    let mut planned = Vec::new();
    let mut failed = false;
    let mut borders = ContourBorders::default();
    for (&key, cell) in &update.micro {
        if !cell.dirty {
            continue;
        }
        match cell.prepare(patch, &field) {
            Ok(plan) => {
                borders.include(key, &plan);
                planned.push((key, plan));
            }
            Err(e) => {
                failed = true;
                for neighbor in edge_neighbors(key).into_iter().flatten() {
                    if !update.micro.contains_key(&neighbor) {
                        update.guard_pending.insert(neighbor);
                    }
                }
                if !update.contour_warned {
                    warn!(
                        "FOREST_LOCAL_CONTOUR_GUARD {:?} {:?}; retaining last valid mesh",
                        key, e
                    );
                    update.contour_warned = true;
                }
            }
        }
    }
    if failed {
        return false;
    }
    // Dirty neighbours participate in the same border union before any old
    // mesh is replaced, giving both sides identical edge vertices.
    borders.dedup();
    let mut ready = Vec::new();
    for (key, plan) in planned {
        match bevel_contour(&update.micro[&key], patch, &field, plan, &borders) {
            Ok(geometry) => ready.push((key, geometry)),
            Err(e) => {
                if !update.contour_warned {
                    warn!(
                        "FOREST_LOCAL_CONTOUR_CONFORM {:?} {:?}; retaining last valid mesh",
                        key, e
                    );
                    update.contour_warned = true;
                }
                return false;
            }
        }
    }
    let mut verts = 0;
    let mut clear = 0.;
    let mut covered = 0.;
    let count = ready.len();
    for (key, geometry) in ready {
        verts += geometry.positions.len();
        clear += geometry.clear_planar_m2;
        covered += geometry.covered_planar_m2;
        update
            .micro
            .get_mut(&key)
            .unwrap()
            .publish(geometry, commands, meshes);
    }
    if count > 0 && (!update.contour_logged || update.contour_warned) {
        info!(
            "FOREST_LOCAL_CONTOUR_PASS cells={} vertices={} clear_planar_m2={:.8} covered_planar_m2={:.8}",
            count, verts, clear, covered
        );
        update.contour_logged = true;
        update.contour_warned = false;
    }
    true
}
fn intersects(min: Vec2, max: Vec2, bounds: Option<(Vec2, Vec2)>, margin: f32) -> bool {
    bounds.is_none_or(|(lo, hi)| {
        max.x >= lo.x - margin
            && max.y >= lo.y - margin
            && min.x <= hi.x + margin
            && min.y <= hi.y + margin
    })
}
fn update_coarse_topology(
    ground: &GroundMesh,
    visibility: &mut Visibility,
    meshes: &mut Assets<Mesh>,
) {
    if let Some(mut mesh) = meshes.get_mut(&ground.handle) {
        mesh.insert_indices(Indices::U32(coarse_shell_indices(&ground.refined)));
    }
    *visibility =
        if ground.refined.len() == STEPS * STEPS || ground.frost.iter().all(|f| f.uploaded == 0) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
}

#[derive(Default)]
pub struct GroundUpdate {
    last_revision: Option<u64>,
    elapsed: f32,
    animating: bool,
    micro: BTreeMap<MicroKey, MicroSnow>,
    restore_pending: BTreeSet<MicroKey>,
    guard_pending: BTreeSet<MicroKey>,
    contour_logged: bool,
    contour_warned: bool,
}

/// Exact dirty bounds are supplied by the authoritative warmth action. If an
/// importer replaces the whole frost state, `changed=None` invalidates every
/// tile. If several actions happened before this tick, the most recent AABB is
/// insufficient and we conservatively resample all vertices. Subsequent
/// animation visits only changing tiles, changing snow shell geometry without
/// editing the fixed terrain geometry.
pub fn update_ground(
    patch: Res<Patch>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    mut grounds: Query<(
        &mut GroundMesh,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut update: Local<GroundUpdate>,
    player: Single<&Transform, With<Player>>,
) {
    let update = &mut *update;
    let revision_changed = update.last_revision != Some(patch.revision);
    if update.last_revision.is_none() {
        update.restore_pending.extend(
            patch
                .restored_fine
                .iter()
                .copied()
                .flat_map(micro_candidates),
        );
    }
    let at = player.translation.xz();
    // Rehydrate sparse restored details near the actual local camera at a
    // bounded rate. Far details stay pending until the player revisits them.
    let chosen: Vec<_> = update
        .restore_pending
        .iter()
        .copied()
        .filter(|&key| (key_origin(key) + Vec2::splat(STEP_M * 0.5)).distance_squared(at) <= 144.)
        .take(12)
        .collect();
    for key in &chosen {
        update.restore_pending.remove(key);
    }
    let mut candidates: BTreeSet<_> = chosen.into_iter().collect();
    let guard: Vec<_> = update.guard_pending.iter().copied().take(12).collect();
    for key in &guard {
        update.guard_pending.remove(key);
    }
    candidates.extend(guard.iter().copied());
    if revision_changed {
        candidates.extend(patch.fine_changed.into_iter().flat_map(micro_candidates));
    }
    let mut forced: BTreeSet<_> = guard.into_iter().collect();
    for &key in &candidates {
        forced.extend(edge_neighbors(key).into_iter().flatten());
    }
    candidates.extend(forced.iter().copied());
    if revision_changed || !candidates.is_empty() {
        let bounds = if revision_changed
            && update
                .last_revision
                .is_some_and(|last| last.wrapping_add(1) == patch.revision)
        {
            patch.changed
        } else if revision_changed {
            None
        } else {
            Some(candidates.iter().fold(
                (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
                |(lo, hi), &key| {
                    let p = key_origin(key);
                    (lo.min(p), hi.max(p + Vec2::splat(STEP_M)))
                },
            ))
        };
        let bounds = if revision_changed && !candidates.is_empty() {
            // A live heat edit may coincide with a distant queued restore.
            // Include both so the picked cells are never silently dropped.
            bounds.map(|(mut lo, mut hi)| {
                for &key in &candidates {
                    let p = key_origin(key);
                    lo = lo.min(p);
                    hi = hi.max(p + Vec2::splat(STEP_M));
                }
                (lo, hi)
            })
        } else {
            bounds
        };
        update.last_revision = Some(patch.revision);
        let mut topology_changed = false;
        for (mut ground, mut visibility, material) in &mut grounds {
            if !intersects(ground.min, ground.max, bounds, STEP_M) {
                continue;
            }
            let ground = &mut *ground;
            for (p, state) in ground.palette.iter().zip(&mut ground.frost) {
                state.set_target(frost_byte(&patch, p.xy));
                ground.animating |= state.active();
            }
            update.animating |= ground.animating;

            if ground.shell.is_none() {
                continue;
            }
            for &key in &candidates {
                let Some(local) = tile_local(key, ground.min) else {
                    continue;
                };
                if update.micro.contains_key(&key) {
                    continue;
                }
                if let Some(cell) = MicroSnow::new(
                    key,
                    local,
                    ground,
                    &patch,
                    material.0.clone(),
                    forced.contains(&key),
                ) {
                    update.micro.insert(key, cell);
                    topology_changed = true;
                }
            }
        }
        for cell in update.micro.values_mut() {
            let min = key_origin(cell.key);
            if intersects(min, min + Vec2::splat(STEP_M), bounds, MICRO_PAD) {
                cell.refresh(&patch);
            }
            update.animating |= cell.animating || cell.dirty;
        }
        if topology_changed {
            sync_micro_edges(&mut update.micro);
            if publish_micro_batch(update, &patch, &mut commands, &mut meshes) {
                for (mut ground, mut visibility, _) in &mut grounds {
                    if ground.shell.is_none() {
                        continue;
                    }
                    let mut changed = false;
                    for (&key, cell) in &update.micro {
                        if cell.published {
                            if let Some(local) = tile_local(key, ground.min) {
                                changed |= ground.refined.insert(local);
                            }
                        }
                    }
                    if changed {
                        update_coarse_topology(&ground, &mut visibility, &mut meshes);
                    }
                }
            }
            update.animating |= update
                .micro
                .values()
                .any(|cell| cell.animating || cell.dirty);
            info!(
                "FOREST_LOCAL_SNOW_REFINED cells={} canonical_contour=true",
                update.micro.len()
            );
        }
    }
    if !update.animating {
        update.elapsed = 0.0;
        return;
    }
    update.elapsed += time.delta_secs();
    if update.elapsed < COLOUR_INTERVAL {
        return;
    }
    let dt = update.elapsed.min(0.25);
    update.elapsed = 0.0;
    update.animating = false;
    for (mut ground, mut visibility, _material) in &mut grounds {
        if !ground.animating {
            continue;
        }
        let ground = &mut *ground;
        let mut dirty = false;
        ground.animating = false;
        let mut guarded = BTreeSet::new();
        if ground.shell.is_some() {
            for (&key, cell) in &update.micro {
                if !cell.published {
                    if let Some(local) = tile_local(key, ground.min) {
                        guarded.extend(corners_for(local));
                    }
                }
            }
        }
        for (i, state) in ground.frost.iter_mut().enumerate() {
            if state.active() {
                if !guarded.contains(&i) {
                    dirty |= state.advance(dt);
                }
                ground.animating |= state.active();
            }
        }
        update.animating |= ground.animating;
        if dirty {
            if let Some(mut m) = meshes.get_mut(&ground.handle) {
                if let Some(shell) = &ground.shell {
                    let positions = shell.positions(&ground.frost);
                    let colours: Vec<Rgba> = ground
                        .palette
                        .iter()
                        .zip(&ground.frost)
                        .map(|(p, f)| snow_colour(*p, f.uploaded))
                        .collect();
                    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
                    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
                    *visibility = if ground.refined.len() == STEPS * STEPS
                        || ground.frost.iter().all(|f| f.uploaded == 0)
                    {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    };
                } else {
                    // Existing lake frost palette transition remains visual only.
                    let colours: Vec<Rgba> = ground
                        .palette
                        .iter()
                        .zip(&ground.frost)
                        .map(|(p, f)| p.colour(f.uploaded))
                        .collect();
                    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
                }
            }
        }
    }
    let mut compact = Vec::new();
    for cell in update.micro.values_mut() {
        cell.advance(dt);
        update.animating |= cell.animating || cell.dirty;
    }
    let uniform: BTreeSet<_> = update
        .micro
        .iter()
        .filter(|(_, c)| c.published && c.uniform_and_settled())
        .map(|(&k, _)| k)
        .collect();
    compact.extend(uniform.iter().copied().filter(|&k| {
        edge_neighbors(k)
            .into_iter()
            .flatten()
            .all(|n| !update.micro.contains_key(&n) || uniform.contains(&n))
    }));
    // A guard may have held coarse vertices back while exact geometry was
    // pending. Never compact a settled fine shell into a lagging coarse shell.
    compact.retain(|key| {
        let cell = &update.micro[key];
        grounds.iter().any(|(ground, _, _)| {
            ground.shell.is_some()
                && tile_local(*key, ground.min).is_some_and(|local| {
                    corners_for(local)
                        .into_iter()
                        .zip(&cell.coarse)
                        .all(|(i, f)| ground.frost[i].uploaded == f.uploaded)
                })
        })
    });
    if !compact.is_empty() {
        for key in &compact {
            if let Some(mut cell) = update.micro.remove(key) {
                if let Some((entity, mesh)) = cell.rendered.take() {
                    commands.entity(entity).despawn();
                    meshes.remove(mesh.id());
                }
            }
        }
        for (mut ground, mut visibility, _material) in &mut grounds {
            if ground.shell.is_none() {
                continue;
            }
            let mut changed = false;
            for &key in &compact {
                if let Some(local) = tile_local(key, ground.min) {
                    changed |= ground.refined.remove(&local);
                }
            }
            if changed {
                update_coarse_topology(&ground, &mut visibility, &mut meshes);
            }
        }
        sync_micro_edges(&mut update.micro);
        info!(
            "FOREST_LOCAL_SNOW_COMPACT removed={} remaining={}",
            compact.len(),
            update.micro.len()
        );
    }
    if publish_micro_batch(update, &patch, &mut commands, &mut meshes) {
        for (mut ground, mut visibility, _) in &mut grounds {
            if ground.shell.is_none() {
                continue;
            }
            let mut changed = false;
            for (&key, cell) in &update.micro {
                if cell.published {
                    if let Some(local) = tile_local(key, ground.min) {
                        changed |= ground.refined.insert(local);
                    }
                }
            }
            if changed {
                update_coarse_topology(&ground, &mut visibility, &mut meshes);
            }
        }
    }
    update.animating |= update
        .micro
        .values()
        .any(|cell| cell.animating || cell.dirty);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    fn test_corners() -> [MicroCorner; 4] {
        [
            Vec3::new(0., 0., 0.),
            Vec3::new(1., 0.2, 0.),
            Vec3::new(0., -0.1, 1.),
            Vec3::new(1., 0.3, 1.),
        ]
        .map(|base| MicroCorner {
            base,
            normal: Vec3::new(-0.2, 1., 0.1).normalize(),
            winter: Vec4::ONE,
        })
    }

    fn test_exact_micro(key: MicroKey, patch: &Patch, corners: [MicroCorner; 4]) -> MicroSnow {
        let mut cell = MicroSnow {
            key,
            corners,
            coarse: [VisualFrost::new(255); 4],
            frost: BTreeMap::new(),
            uniform_target: None,
            edges: [false; 4],
            material: Handle::default(),
            rendered: None,
            published: false,
            animating: false,
            dirty: true,
        };
        cell.refresh_exact(patch).unwrap();
        cell.advance(MELT_SECONDS);
        cell
    }
    fn uv_triangle_area(geometry: &ContourMesh) -> f64 {
        geometry
            .indices
            .chunks_exact(3)
            .map(|p| {
                let a = Vec2::from_array(geometry.uv[p[0] as usize]) * 4.;
                let b = Vec2::from_array(geometry.uv[p[1] as usize]) * 4.;
                let c = Vec2::from_array(geometry.uv[p[2] as usize]) * 4.;
                0.5 * (b - a).perp_dot(c - a).abs() as f64
            })
            .sum()
    }
    fn assert_conformed_depth(geometry: &ContourMesh) -> (usize, f32) {
        let points: Vec<_> = geometry
            .uv
            .iter()
            .map(|uv| Vec2::from_array(*uv) * 4.)
            .collect();
        let locations: BTreeMap<_, _> = points
            .iter()
            .enumerate()
            .map(|(i, &p)| (point_key(p), i))
            .collect();
        // Every chart location is welded to a unique height and normal.
        assert_eq!(locations.len(), points.len());
        let index = ConformIndex::new(points.iter().copied());
        let mut probes = 0;
        let mut hanging = 0;
        let mut max_gap = 0f32;
        for tri in geometry.indices.chunks_exact(3) {
            for i in 0..3 {
                let a = tri[i] as usize;
                let b = tri[(i + 1) % 3] as usize;
                let d = points[b] - points[a];
                let len = d.length_squared();
                if len <= 1e-14 {
                    continue;
                }
                for p in index
                    .edge_points(points[a], points[b], &mut probes)
                    .unwrap()
                    .into_iter()
                    .skip(1)
                {
                    let j = locations[&point_key(p)];
                    let t = (p - points[a]).dot(d) / len;
                    let expected = Vec3::from_array(geometry.positions[a])
                        .lerp(Vec3::from_array(geometry.positions[b]), t);
                    let gap = expected.distance(Vec3::from_array(geometry.positions[j]));
                    max_gap = max_gap.max(gap);
                    hanging += 1;
                }
            }
        }
        assert!(
            max_gap <= 20e-6,
            "unexpected snow surface crack {max_gap} m ({hanging} points)"
        );
        (hanging, max_gap)
    }
    #[test]
    fn exact_contour_conforming_regression_flat_and_sloped() {
        for slope in [0., 0.2] {
            let mut patch = Patch::new(DVec3::Y);
            let key = (140, 140);
            patch
                .mask
                .apply_budgeted_disc(
                    patch.direction(0.5, 0.5),
                    (0.01 / std::f64::consts::PI).sqrt(),
                    0.01,
                )
                .unwrap();
            let corners = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|p| MicroCorner {
                base: Vec3::new(p.x, p.x * slope, p.y),
                normal: Vec3::new(-slope, 1., 0.).normalize(),
                winter: Vec4::ONE,
            });
            let mut cells = BTreeMap::new();
            cells.insert(key, test_exact_micro(key, &patch, corners));
            let field = BevelField::new(&patch, &cells);
            let geometry = cells[&key].build(&patch, &field).unwrap();
            assert!((uv_triangle_area(&geometry) - geometry.covered_planar_m2).abs() < 2e-6);
            let (hanging, gap) = assert_conformed_depth(&geometry);
            let base = Vec3::new(-slope, 1., 0.).normalize();
            let mut min_dot = 1f32;
            for n in geometry.normals.iter().copied().map(Vec3::from_array) {
                assert!(n.is_finite() && (n.length() - 1.).abs() < 1e-5);
                min_dot = min_dot.min(n.dot(base));
            }
            // No matte shoulder can tilt more than the stated cosmetic cap;
            // the gradient must still give the bevel some shading relief.
            assert!(min_dot >= 1. / (1f32 + 0.30 * 0.30).sqrt() - 1e-5);
            assert!(min_dot < 0.9995, "bevel shading was flattened entirely");
            println!(
                "FOREST_LOCAL_CONFORM slope={slope:.3} hanging={hanging} max_gap_m={gap:.9} min_normal_dot={min_dot:.6} covered={:.8}",
                geometry.covered_planar_m2
            );
        }
    }
    #[test]
    fn exact_contour_bevel_preserves_area_slope_and_submerged_alpha() {
        let mut patch = Patch::new(DVec3::Y);
        let key = (140, 140);
        let dir = patch.direction(0.5, 0.5);
        let d = patch
            .mask
            .apply_budgeted_disc(dir, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        assert!((0.0099..=0.01).contains(&d.newly_thawed_m2));
        let corners = test_corners();
        let mut cells = BTreeMap::new();
        cells.insert(key, test_exact_micro(key, &patch, corners));
        let field = BevelField::new(&patch, &cells);
        let cell = &cells[&key];
        let geometry = cell.build(&patch, &field).unwrap();
        assert!(geometry.clear_planar_m2 > 0.005 && geometry.clear_planar_m2 < 0.011);
        assert!((uv_triangle_area(&geometry) - geometry.covered_planar_m2).abs() < 2e-6);
        assert!(geometry.colours.iter().all(|c| (c[3] - 1.).abs() < 1e-6));
        let mut near = 0;
        let mut far = 0;
        for (position, uv) in geometry.positions.iter().zip(&geometry.uv) {
            let xy = Vec2::from_array(*uv) * 4.;
            let weights = contour_weights(key, xy);
            let base = weighted_vec3(corners.map(|c| c.base), weights);
            let n = weighted_vec3(corners.map(|c| c.normal), weights).normalize_or_zero();
            let delta = Vec3::from_array(*position) - base;
            let h = delta.dot(n);
            assert!(delta.cross(n).length() < 2e-6);
            assert!((-2e-6..=SNOW_DEPTH_M + 2e-6).contains(&h));
            if xy.distance(Vec2::splat(0.5)) < 0.13 && h > 0.002 && h < SNOW_DEPTH_M - 0.002 {
                near += 1;
            }
            if xy.distance(Vec2::splat(0.5)) > 0.25 && (h - SNOW_DEPTH_M).abs() < 2e-6 {
                far += 1;
            }
        }
        assert!(near > 0 && far > 0);
        let hidden = corners.map(|mut c| {
            c.winter.w = 0.;
            c
        });
        cells.insert(key, test_exact_micro(key, &patch, hidden));
        let hidden = cells[&key].build(&patch, &field).unwrap();
        assert!(hidden.colours.iter().all(|c| c[3] == 0.));
        assert!((hidden.clear_planar_m2 - geometry.clear_planar_m2).abs() < 1e-10);
        println!(
            "FOREST_LOCAL_CONTOUR_BEVEL exact_clear_m2={:.8} opaque_area_m2={:.8} tapered_vertices={} frozen_vertices={} hidden_lakebed=true",
            geometry.clear_planar_m2, geometry.covered_planar_m2, near, far
        );
    }
    #[test]
    fn exact_contour_cube_seam_two_refined_neighbors_share_bevel_field() {
        let mut patch = Patch::new(DVec3::new(1., 0., 1.));
        let d = patch
            .mask
            .apply_budgeted_disc(
                patch.direction(0., 0.5),
                (0.01 / std::f64::consts::PI).sqrt(),
                0.01,
            )
            .unwrap();
        assert!((0.0099..=0.01).contains(&d.newly_thawed_m2));
        let keys = [(139, 140), (140, 140)];
        let mut cells = BTreeMap::new();
        for key in keys {
            let origin = key_origin(key);
            let corners = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|q| {
                let p = origin + q;
                MicroCorner {
                    base: Vec3::new(p.x, 0.2 * p.x - 0.1 * p.y, p.y),
                    normal: Vec3::new(-0.2, 1., 0.1).normalize(),
                    winter: Vec4::ONE,
                }
            });
            cells.insert(key, test_exact_micro(key, &patch, corners));
        }
        sync_micro_edges(&mut cells);
        // Fixture has only two tiles; no actual outside coarse geometry.
        for cell in cells.values_mut() {
            cell.edges = [false; 4];
        }
        let field = BevelField::new(&patch, &cells);
        let mut clear = 0.;
        let mut total = 0.;
        let mut borders = ContourBorders::default();
        let mut plans = Vec::new();
        for cell in cells.values() {
            let plan = cell.prepare(&patch, &field).unwrap();
            borders.include(cell.key, &plan);
            plans.push((cell, plan));
        }
        borders.dedup();
        let mut sides = Vec::new();
        for (cell, plan) in plans {
            let geometry = bevel_contour(cell, &patch, &field, plan, &borders).unwrap();
            clear += geometry.clear_planar_m2;
            total += uv_triangle_area(&geometry);
            assert!((uv_triangle_area(&geometry) - geometry.covered_planar_m2).abs() < 2e-6);
            assert_conformed_depth(&geometry);
            // Collect the actual rendered seam segments, not only vertex IDs:
            // one side legitimately contains no edge across certified-clear
            // intervals; F32 near-equal endpoints may also differ in bits.
            let mut seam = Vec::<(f32, Vec3, f32, Vec3)>::new();
            for tri in geometry.indices.chunks_exact(3) {
                for i in 0..3 {
                    let a = tri[i] as usize;
                    let b = tri[(i + 1) % 3] as usize;
                    let pa = Vec2::from_array(geometry.uv[a]) * 4.;
                    let pb = Vec2::from_array(geometry.uv[b]) * 4.;
                    if pa.x.abs() < 1e-7 && pb.x.abs() < 1e-7 && (pa.y - pb.y).abs() > 1e-8 {
                        seam.push((
                            pa.y,
                            Vec3::from_array(geometry.positions[a]),
                            pb.y,
                            Vec3::from_array(geometry.positions[b]),
                        ));
                    }
                }
            }
            sides.push(seam);
        }
        let mut matched = 0;
        let mut maxgap = 0f32;
        let mut clear_edge = 0;
        for i in 0..2 {
            for &(z0, p0, z1, p1) in &sides[i] {
                for (z, p) in [(z0, p0), (z1, p1), ((z0 + z1) * 0.5, (p0 + p1) * 0.5)] {
                    let other = sides[1 - i]
                        .iter()
                        .filter_map(|&(a, pa, b, pb)| {
                            if z >= a.min(b) - 2e-7 && z <= a.max(b) + 2e-7 {
                                Some(pa.lerp(pb, ((z - a) / (b - a)).clamp(0., 1.)))
                            } else {
                                None
                            }
                        })
                        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
                    if let Some(other) = other {
                        matched += 1;
                        maxgap = maxgap.max(p.distance(other));
                    } else {
                        // A seam can have snow on only one side exactly along
                        // a clear canonical boundary; then the covered edge
                        // tapers all the way to its unchanged earth support.
                        let base = Vec3::new(0., -0.1 * z, z);
                        assert!(
                            p.distance(base) < 20e-6,
                            "unmatched snowy seam at z={z} h={} m",
                            p.distance(base)
                        );
                        clear_edge += 1;
                    }
                }
            }
        }
        println!(
            "FOREST_LOCAL_CONFORM_SEAM matched={matched} clear_edge={clear_edge} max_gap_m={maxgap:.9}"
        );
        assert!(
            matched > 3 && maxgap < 20e-6,
            "shared seam crack {maxgap} m"
        );
        assert!(clear > 0.005 && clear < 0.011);
        assert!((clear + total - 2.).abs() < 4e-6);
        let zero = field.cells.iter().find(|c| c.depth == 0.).unwrap();
        let center = zero.quad.iter().copied().sum::<Vec2>() / 4.;
        assert!(field.height(center, 1.) < 0.01);
        assert!(field.height(Vec2::new(0., 0.75), 1.) > 0.99);
    }

    #[test]
    fn micro_hauch_is_small_and_earth_never_moves() {
        let corners = test_corners();
        let coarse = [VisualFrost::new(255); 4];
        let center = Vec2::new(0.5, 0.5);
        let mut cleared = Vec::new();
        for iz in 0..MICRO_SIDE {
            for ix in 0..MICRO_SIDE {
                let xy = Vec2::new(ix as f32 * MICRO_STEP, iz as f32 * MICRO_STEP);
                let hit = xy.distance(center) <= (0.01 / std::f32::consts::PI).sqrt();
                let frost = if hit { 0 } else { 255 };
                let vertex = micro_vertex(&corners, &coarse, frost, [true; 4], ix, iz);
                let base = weighted_vec3(corners.map(|c| c.base), micro_weights(ix, iz));
                if hit {
                    cleared.push(xy);
                    assert!((Vec3::from_array(vertex.position) - base).length() < 1e-6);
                    assert_eq!(vertex.colour[3], 0.);
                } else {
                    assert!((Vec3::from_array(vertex.position).distance(base) - 0.15).abs() < 1e-5);
                    assert!((vertex.colour[3] - 1.).abs() < 1e-6);
                }
            }
        }
        let min = cleared.iter().copied().reduce(Vec2::min).unwrap();
        let max = cleared.iter().copied().reduce(Vec2::max).unwrap();
        assert!((0.075..=0.15).contains(&(max.x - min.x)));
        assert!((0.075..=0.15).contains(&(max.y - min.y)));
        assert!(cleared.len() < 25, "no meter-wide rectangle");
        assert_eq!(corners[1].base, Vec3::new(1., 0.2, 0.));
        let refined = BTreeSet::from([9usize]);
        let indices = coarse_shell_indices(&refined);
        assert_eq!(indices.len(), STEPS * STEPS * 6 - 6);
        assert_eq!(micro_indices().len(), MICRO_STEPS * MICRO_STEPS * 6);
    }

    #[test]
    fn micro_coarse_boundary_matches_exact_triangle_edge() {
        let corners = test_corners();
        let coarse = [
            VisualFrost::new(255),
            VisualFrost::new(128),
            VisualFrost::new(0),
            VisualFrost::new(151),
        ];
        for q in 0..MICRO_SIDE {
            let v = micro_vertex(&corners, &coarse, 1, [true; 4], 0, q);
            let t = q as f32 / MICRO_STEPS as f32;
            let a = corners[0].base + corners[0].normal * SNOW_DEPTH_M;
            let b = corners[2].base;
            assert!(Vec3::from_array(v.position).distance(a.lerp(b, t)) < 1e-6);
            assert!((v.colour[3] - (1. - t)).abs() < 1e-6);
        }
        // Fine dirty bounds at a grid corner include all four neighbors.
        let around_corner =
            micro_candidates((Vec2::splat(-0.03), Vec2::splat(0.03))).collect::<BTreeSet<_>>();
        assert_eq!(around_corner.len(), 4);
        assert!(around_corner.contains(&(139, 139)) && around_corner.contains(&(140, 140)));
    }

    #[test]
    fn earth_texture_uv_and_pigment_vary_without_tile_repetition() {
        assert_eq!(earth_uv(-HALF, -HALF), [0., 0.]);
        assert_eq!(earth_uv(HALF, HALF), [1., 1.]);
        assert_eq!(earth_uv(0., 0.), [0.5, 0.5]);
        let x = -17.32;
        let z = 26.48;
        let grass = earth_texel(x, z, 10., 2.45);
        let dirt = earth_texel(x, z, 0., 2.45);
        assert!(grass[1] > grass[0], "grass is green: {grass:?}");
        assert!(dirt[0] > dirt[1], "dirt is warmly coloured: {dirt:?}");
        assert_eq!(grass, earth_texel(x, z, 10., 2.45));
        let variants: std::collections::BTreeSet<_> = (0..32)
            .map(|i| earth_texel(x + i as f32 * 0.74, z - i as f32 * 0.49, 10., 2.45))
            .collect();
        assert!(variants.len() > 20);
        for colour in variants.iter().chain([grass, dirt].iter()) {
            assert_eq!(colour[3], 255);
        }
    }

    #[test]
    fn habitat_stamps_clip_at_patch_edge_and_keep_channels_independent() {
        let mut cover = crate::preview_layout::GroundCover {
            trees: vec![Vec2::ZERO, Vec2::ONE],
            moss: vec![Vec2::splat(-HALF)],
        };
        let m = habitat_mask(&cover);
        assert_eq!(m[0], [0., 1.]);
        assert_eq!(m[CELLS], [0.; 2]);
        assert_eq!(m[m.len() / 2], [1., 0.]);
        cover.trees.reverse();
        assert_eq!(m, habitat_mask(&cover));
    }

    #[test]
    fn submerged_bed_has_no_second_snow_surface() {
        let corners = test_corners().map(|mut c| {
            c.winter.w = 0.;
            c
        });
        let frost = [VisualFrost::new(255); 4];
        for i in [0, MICRO_STEPS / 2, MICRO_STEPS] {
            assert_eq!(
                micro_vertex(&corners, &frost, 255, [true; 4], i, i).colour[3],
                0.
            );
        }
        let mut bed = earth_palette(0., 0., Vec3::Y, true);
        let submerged = Sample {
            p: Vec3::new(0., -2., 0.),
            water: Some(0.),
        };
        bed.winter[3] = bank_snow_mask(submerged, Vec3::Y);
        assert_eq!(snow_colour(bed, 255)[3], 0.);
        assert_eq!(lake_palette(0., 0., 2.).colour(255)[3], 1.);
    }

    #[test]
    fn frozen_bank_meets_the_ice_instead_of_cutting_each_edge_in_half() {
        let mut p = earth_palette(0., 0., Vec3::Y, true);
        for normal in [Vec3::Y, Vec3::new(0.6, 0.8, 0.)] {
            let mut last = 1.;
            for step in 0..=500 {
                let depth = step as f32 * 0.001;
                let s = Sample {
                    p: Vec3::new(0., -depth, 0.),
                    water: Some(0.),
                };
                let mask = bank_snow_mask(s, normal);
                assert!(mask <= last);
                last = mask;
                let roof = snow_position(s.p.to_array(), normal.to_array(), 255)[1];
                if (roof - WATER_BIAS).abs() > 1e-6 {
                    assert_eq!(mask >= 0.5, roof > WATER_BIAS);
                }
                p.winter[3] = mask;
                assert_eq!(snow_colour(p, 0)[3], 0.);
                assert_eq!(bank_snow_mask(Sample { water: None, ..s }, normal), 1.);
            }
        }
    }

    #[test]
    fn lake_ice_remains_opaque_and_thawed_edge_reveals_bed() {
        let shore = lake_palette(0., 0., 0.);
        let deep = lake_palette(0., 0., 2.);
        assert_eq!(shore.colour(255)[3], 1.);
        assert_eq!(deep.colour(255)[3], 1.);
        assert!(shore.colour(0)[3] < deep.colour(0)[3]);
        assert!(deep.colour(0)[3] < 1.);
    }

    #[test]
    fn lake_reads_in_shallow_water_without_tinting_dry_land_or_ice() {
        let water = |d| lake_palette(-44., -57.8, d);
        assert_eq!(water(-0.02).summer[3], 0.);
        assert_eq!(water(0.).summer[3], 0.);
        assert!((0.24..0.30).contains(&water(0.09).summer[3]));
        assert!((0.50..0.6).contains(&water(0.32).summer[3]));
        assert!((water(3.).summer[3] - 0.72).abs() < 1e-6);
        let ice = water(0.).colour(255);
        let mut last_alpha = 0.;
        for i in 0..=250 {
            let p = water(i as f32 * 0.01);
            let [r, g, b, a] = p.summer;
            assert!(g > r && b > r && a >= last_alpha);
            assert_eq!(p.colour(255), ice);
            last_alpha = a;
        }
    }

    #[test]
    fn detail_mips_preserve_layer_order_and_linear_channels() {
        let image = detail_array();
        let data = image.data.unwrap();
        let stride = 4 * (0..10).map(|i| (512usize >> i).pow(2)).sum::<usize>();
        assert_eq!(data.len(), stride * 10);
        assert_eq!(image.texture_descriptor.mip_level_count, 10);
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        let source = include_bytes!("../../assets/studio/ground/detail.bin");
        for (layer, original) in data
            .chunks_exact(stride)
            .zip(source.chunks_exact(512 * 512 * 4))
        {
            assert_eq!(&layer[..original.len()], original);
            for c in 0..4 {
                let average = original[c..]
                    .iter()
                    .step_by(4)
                    .map(|v| *v as f32)
                    .sum::<f32>()
                    / (512. * 512.);
                assert!((layer[stride - 4 + c] as f32 - average).abs() < 4.);
            }
        }
    }

    #[test]
    fn earth_mips_keep_opaque_linear_light_average() {
        let mut source = [
            0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ]
        .to_vec();
        let levels = append_earth_mips(&mut source, 2);
        assert_eq!(levels, 2);
        assert_eq!(source.len(), 20);
        assert!((187..=189).contains(&source[16]));
        assert_eq!(source[16], source[17]);
        assert_eq!(source[17], source[18]);
        assert_eq!(source[19], 255);
    }

    #[test]
    fn snow_shell_retreats_only_along_support_normal() {
        let base = Vec3::new(4.5, 6.0, -9.0);
        let normal = Vec3::new(0.36, 0.8, 0.48).normalize();
        let other = Vec3::new(-8., 2., 1.);
        let shell = SnowShell {
            positions: vec![base.to_array(), other.to_array()],
            normals: vec![normal.to_array(), Vec3::Y.to_array()],
        };
        let mut frost = [VisualFrost::new(255), VisualFrost::new(255)];
        let full = shell.positions(&frost);
        frost[0] = VisualFrost::new(128);
        let half = shell.positions(&frost);
        frost[0] = VisualFrost::new(0);
        let zero = shell.positions(&frost);
        let delta_full = Vec3::from_array(full[0]) - base;
        let delta_half = Vec3::from_array(half[0]) - base;
        assert!((delta_full.length() - 0.15).abs() < 1e-5);
        assert!((delta_half.length() - 0.15 * 128.0 / 255.0).abs() < 1e-5);
        assert!(delta_full.cross(normal).length() < 1e-5);
        assert!(delta_half.cross(normal).length() < 1e-5);
        assert_eq!(zero[0], base.to_array());
        // Unheated snow and both underlying earth support points never move.
        assert_eq!(full[1], half[1]);
        assert_eq!(half[1], zero[1]);
        assert_eq!(shell.positions, vec![base.to_array(), other.to_array()]);
        assert_eq!(shell.normals[0], normal.to_array());
    }

    #[test]
    fn nonzero_snow_keeps_exact_winter_colour_and_opaque_alpha() {
        let palette = Palette {
            xy: Vec2::ZERO,
            summer: rgb(70, 111, 53),
            winter: rgb(245, 249, 253),
        };
        for byte in [1, 64, 128, 200, 255] {
            assert_eq!(snow_colour(palette, byte), palette.winter);
        }
        let clear = snow_colour(palette, 0);
        assert_eq!(clear[3], 0.0);
        assert_eq!(clear[..3], palette.winter[..3]);
    }

    #[test]
    fn colour_endpoints_and_transition_are_stable() {
        let p = Palette {
            xy: Vec2::ZERO,
            summer: rgb(90, 130, 50),
            winter: rgb(240, 245, 245),
        };
        assert_eq!(p.colour(0), p.summer);
        let w = p.colour(255);
        for i in 0..4 {
            assert!((w[i] - p.winter[i]).abs() < 1e-6);
        }
        let m = p.colour(127);
        for i in 0..3 {
            assert!(m[i] > p.summer[i] && m[i] < p.winter[i]);
        }
        assert_eq!(grain(-10.0, -20.0, 1.15), grain(-10.0, -20.0, 1.15));
    }
    #[test]
    fn local_melt_is_monotone_and_never_touches_other_side() {
        let mut hit = VisualFrost::new(255);
        let mut untouched = VisualFrost::new(255);
        hit.set_target(0);
        // The opposite side remains frozen even while sharing the same tile.
        for _ in 0..15 {
            let previous = hit.uploaded;
            hit.advance(COLOUR_INTERVAL);
            assert!(hit.uploaded <= previous);
            assert!(!untouched.advance(COLOUR_INTERVAL));
            assert_eq!(untouched.uploaded, 255);
        }
        assert_eq!(hit.uploaded, 0);
        assert!(!hit.active());
        assert!(!hit.advance(COLOUR_INTERVAL));
    }

    #[test]
    fn partial_heat_ends_at_exact_sample_and_tile_edges_match() {
        let mut a = VisualFrost::new(255);
        let mut b = a;
        a.set_target(151);
        b.set_target(151);
        for _ in 0..12 {
            a.advance(COLOUR_INTERVAL);
            b.advance(COLOUR_INTERVAL);
            assert_eq!(a.uploaded, b.uploaded);
            assert!(a.uploaded >= 151);
        }
        assert_eq!(a.uploaded, 151);
        assert!(!a.active());
        assert!(!a.advance(COLOUR_INTERVAL));
        a.set_target(80);
        b.set_target(80);
        a.advance(0.05);
        b.advance(0.05);
        assert!(a.uploaded < 151 && a.uploaded > 80);
        assert_eq!(a.uploaded, b.uploaded);
    }

    #[test]
    fn shore_clip_keeps_winding_and_dry_triangles_absent() {
        let wet = Sample {
            p: Vec3::new(0.0, -2.0, 0.0),
            water: Some(0.0),
        };
        let a = Sample {
            p: Vec3::new(0.0, 1.0, 1.0),
            water: None,
        };
        let b = Sample {
            p: Vec3::new(1.0, 1.0, 0.0),
            water: None,
        };
        let poly = clipped_water_triangle([wet, a, b]);
        assert_eq!(poly.len(), 3);
        assert!((poly[1] - poly[0]).cross(poly[2] - poly[0]).y > 0.0);
        assert!(poly.iter().all(|p| p.y.abs() < 0.03));
        assert!(clipped_water_triangle([a, a, b]).is_empty());
        assert_eq!(
            clipped_water_triangle([
                wet,
                Sample {
                    p: a.p,
                    water: Some(1.5)
                },
                b
            ])
            .len(),
            4
        );
    }
}
