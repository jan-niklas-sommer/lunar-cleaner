//! E247 native preview terrain. All heights are queried from the immutable
//! ForestSurfaceV1 Patch. Frost edits only a mesh's vertex colours; positions,
//! normals, indices, world support and the hydrostatic shoreline never move.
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

/// Visual cache only. `Patch` owns the authoritative sparse frost state.
#[derive(Component)]
pub struct GroundMesh {
    handle: Handle<Mesh>,
    min: Vec2,
    max: Vec2,
    palette: Vec<Palette>,
    sampled: Vec<u8>,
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
    let tint = broad * 0.58 + mid * 0.30 + fine * 0.12;
    let slope = smooth(0.07, 0.38, 1.0 - normal.y);
    let mut green = mix(rgb(91, 128, 62), rgb(154, 181, 91), tint);
    green = mix(green, rgb(105, 121, 71), slope * 0.42);
    if near_water {
        green = mix(green, rgb(110, 125, 83), 0.42);
    }
    let mut snow = mix(
        rgb(213, 230, 238),
        rgb(246, 245, 237),
        broad * 0.64 + mid * 0.22 + fine * 0.14,
    );
    snow = mix(snow, rgb(183, 210, 225), slope * 0.35);
    let d = path_distance(x, z);
    let width = path_width(x, z).max(0.01);
    // Organic irregular path shoulders, visibly packed snow in winter and
    // warm earth after heating. Underlying heights remain identical.
    let edge_width = 0.46 + 0.36 * mid;
    let path_weight = 1.0 - smooth(width - 0.25, width + edge_width, d + (fine - 0.5) * 0.30);
    let path_earth = mix(rgb(151, 112, 78), rgb(191, 157, 111), tint);
    let path_snow = mix(rgb(146, 161, 168), rgb(187, 199, 199), tint);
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
) -> GroundMesh {
    let sampled = palette.iter().map(|p| frost_byte(patch, p.xy)).collect();
    GroundMesh {
        handle,
        min,
        max,
        palette,
        sampled,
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
        base_color_texture: Some(snow_texture),
        base_color: Color::WHITE,
        perceptual_roughness: 0.91,
        metallic: 0.0,
        reflectance: 0.18,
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
            let colour = colours(patch, &palette);
            let handle = meshes.add(mesh(positions, normals, uv, colour, indices));
            commands.spawn((
                Name::new("ForestSurfaceV1 · fixed earth tile"),
                Mesh3d(handle.clone()),
                MeshMaterial3d(ground_mat.clone()),
                Transform::IDENTITY,
                build_cache(patch, palette, handle, min, max),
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
                    build_cache(patch, water_palette, handle, min, max),
                ));
            }
        }
    }
    info!(
        "FOREST_GROUND_READY earth_tiles={} earth_triangles={} lake_tiles={} lake_triangles={} step_m={STEP_M:.2}",
        TILES * TILES,
        CELLS * CELLS * 2,
        water_tiles,
        water_triangles
    );
}

/// Exact dirty bounds are supplied by the authoritative warmth action. If an
/// importer replaces the whole frost state, `changed=None` invalidates every
/// tile. Neither unchanged cached colours nor geometry are submitted again.
pub fn update_ground(
    patch: Res<Patch>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut grounds: Query<&mut GroundMesh>,
    mut last: Local<Option<u64>>,
) {
    if *last == Some(patch.revision) {
        return;
    }
    *last = Some(patch.revision);
    for mut ground in &mut grounds {
        if let Some((min, max)) = patch.changed {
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
        let mut dirty = false;
        for (p, previous) in ground.palette.iter().zip(&mut ground.sampled) {
            let current = frost_byte(&patch, p.xy);
            if current != *previous {
                *previous = current;
                dirty = true;
            }
        }
        if dirty {
            if let Some(mut m) = meshes.get_mut(&ground.handle) {
                let colour: Vec<Rgba> = ground
                    .palette
                    .iter()
                    .zip(&ground.sampled)
                    .map(|(p, f)| p.colour(*f))
                    .collect();
                // Only the colour vertex attribute changes. No collision or
                // terrain rebuilding, index regeneration, or position edits.
                m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colour);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
