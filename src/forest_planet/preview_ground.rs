//! E247 native preview terrain. All heights are queried from the immutable
//! ForestSurfaceV1 Patch. The opaque snow shell shrinks orthogonally into the
//! immutable earth beneath it. Earth vertices, normals, world support and
//! the hydrostatic shoreline never move; the lakes retain their visual blend.
use crate::{
    HALF, Patch,
    preview_layout::{path_distance, path_width},
};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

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
    colour[3] = if frost == 0 { 0.0 } else { 1.0 };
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

fn lake_palette(x: f32, z: f32) -> Palette {
    let tint = grain(x + 32.0, z - 90.0, 11.0) * 0.72 + grain(x, z, 2.1) * 0.28;
    Palette {
        xy: Vec2::new(x, z),
        summer: mix(rgb(52, 127, 141), rgb(101, 182, 183), tint),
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

pub fn spawn_ground(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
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
    let ground_mat = materials.add(StandardMaterial {
        // The grass/path palette is independent from the snow texture and
        // does not change while heat is applied.
        base_color: Color::WHITE,
        perceptual_roughness: 0.94,
        metallic: 0.0,
        reflectance: 0.16,
        ..default()
    });
    // No spawn API change: enqueue the one generated Image into the world's
    // asset collection during the same startup pass, before any render frame.
    let texture_material = ground_mat.clone();
    commands.queue(move |world: &mut World| {
        let texture = world
            .resource_mut::<Assets<Image>>()
            .add(bake_earth_texture());
        if let Some(mut material) = world
            .resource_mut::<Assets<StandardMaterial>>()
            .get_mut(&texture_material)
        {
            material.base_color_texture = Some(texture);
        }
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
            global_palette.push(earth_palette(s.p.x, s.p.z, normal, shoreline));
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
            let mut indices = Vec::with_capacity(STEPS * STEPS * 6);
            for dz in 0..=STEPS {
                for dx in 0..=STEPS {
                    let k = first + dz * stride + dx;
                    let p = field[k].p;
                    positions.push(p.to_array());
                    normals.push(global_normals[k]);
                    uv.push([p.x * 0.25, p.z * 0.25]);
                    palette.push(global_palette[k]);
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
                            water_palette.push(lake_palette(p.x, p.z));
                        }
                        for i in 1..poly.len() - 1 {
                            water_indices.extend([base, base + i as u32, base + i as u32 + 1]);
                        }
                    }
                }
            }
            // Earth has its own unique world-space texture, so vertex colours
            // stay neutral. The snow mesh still uses the authored repeat UV.
            let earth_colour = vec![[1., 1., 1., 1.]; positions.len()];
            let base_uv = positions.iter().map(|p| earth_uv(p[0], p[2])).collect();
            let earth_handle = meshes.add(mesh(
                positions.clone(),
                normals.clone(),
                base_uv,
                earth_colour,
                indices.clone(),
            ));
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

#[derive(Default)]
pub struct GroundUpdate {
    last_revision: Option<u64>,
    elapsed: f32,
    animating: bool,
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
    mut grounds: Query<(&mut GroundMesh, &mut Visibility)>,
    mut update: Local<GroundUpdate>,
) {
    let revision_changed = update.last_revision != Some(patch.revision);
    if revision_changed {
        let bounds = if update
            .last_revision
            .is_some_and(|last| last.wrapping_add(1) == patch.revision)
        {
            patch.changed
        } else {
            None
        };
        update.last_revision = Some(patch.revision);
        for (mut ground, _visibility) in &mut grounds {
            if let Some((min, max)) = bounds {
                // Both copies of tile-boundary vertices must receive the same
                // samples and subsequent time step.
                let margin = Vec2::splat(STEP_M);
                if ground.max.x < min.x - margin.x
                    || ground.max.y < min.y - margin.y
                    || ground.min.x > max.x + margin.x
                    || ground.min.y > max.y + margin.y
                {
                    continue;
                }
            }
            let ground = &mut *ground;
            for (p, state) in ground.palette.iter().zip(&mut ground.frost) {
                state.set_target(frost_byte(&patch, p.xy));
                ground.animating |= state.active();
            }
            update.animating |= ground.animating;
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
    for (mut ground, mut visibility) in &mut grounds {
        if !ground.animating {
            continue;
        }
        let ground = &mut *ground;
        let mut dirty = false;
        ground.animating = false;
        for state in &mut ground.frost {
            if state.active() {
                dirty |= state.advance(dt);
                ground.animating |= state.active();
            }
        }
        update.animating |= ground.animating;
        if dirty {
            if let Some(mut m) = meshes.get_mut(&ground.handle) {
                if let Some(shell) = &ground.shell {
                    // Absolute support + unit normal * visual depth. No
                    // accumulated drift, lateral shrink, or ground movement.
                    let positions = shell.positions(&ground.frost);
                    let colours: Vec<Rgba> = ground
                        .palette
                        .iter()
                        .zip(&ground.frost)
                        .map(|(p, f)| snow_colour(*p, f.uploaded))
                        .collect();
                    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
                    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
                    // Fully clear tiles are cheaply skipped by the renderer.
                    *visibility = if ground.frost.iter().any(|f| f.uploaded != 0) {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                } else {
                    // Existing lake frost palette transition remains visual
                    // only and uses the same fixed hydrostatic water support.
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
}

#[cfg(test)]
mod tests {
    use super::*;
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
