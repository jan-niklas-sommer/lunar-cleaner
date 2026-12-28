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
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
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
            let earth_colour = palette.iter().map(|p| p.summer).collect();
            let earth_handle = meshes.add(mesh(
                positions.clone(),
                normals.clone(),
                uv.clone(),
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
