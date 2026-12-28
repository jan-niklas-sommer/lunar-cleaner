//! E286 compact, repeatable native snow/ice material inspection only. No
//! persistent save, world, player economy or spherical authority is touched.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

#[derive(Resource, Clone, Copy, Debug)]
pub struct TestFieldHeatInput {
    pub origin: Vec3,
    pub direction: Vec3,
    pub held: bool,
    pub reset: bool,
    pub radius_m: f32,
    pub reach_m: f32,
    pub contact: Option<Vec3>,
    pub dt_s: f32,
}
impl TestFieldHeatInput {
    pub fn hit_limit(&self) -> f32 {
        let reach = self.reach_m.max(0.);
        self.contact.map_or(reach, |p| reach.min(self.origin.distance(p) + 0.12))
    }
}
impl Default for TestFieldHeatInput {
    fn default() -> Self {
        Self {
            origin: Vec3::ZERO,
            direction: Vec3::NEG_Y,
            held: false,
            reset: false,
            radius_m: 1.0,
            reach_m: 35.,
            contact: None,
            dt_s: 0.,
        }
    }
}
#[derive(Resource, Clone, Copy, Debug)]
pub struct TestFieldSnowConfig {
    pub ground_center: Vec2,
    pub lake_center: Vec2,
}
impl Default for TestFieldSnowConfig {
    fn default() -> Self {
        Self {
            ground_center: Vec2::new(-8., 12.),
            lake_center: Vec2::new(8., 12.),
        }
    }
}
/// Exact isolated planar scalar field: each shared node has one depth. It
/// shrinks only along the underlying plane's +Y normal, never by alpha.
const STEP: f32 = 0.125;
const MAX_DT: f32 = 0.15;
const MELT_RATE: f32 = 1.5;
const BASE_Y: f32 = 0.025;
#[derive(Clone, Copy, PartialEq, Eq)]
enum PadKind {
    Snow,
    Lake,
}
struct Pad {
    center: Vec2,
    size: Vec2,
    nx: usize,
    nz: usize,
    base_y: f32,
    depth: f32,
    kind: PadKind,
    frost: Vec<f32>,
    mesh: Handle<Mesh>,
}
impl Pad {
    fn new(center: Vec2, size: Vec2, kind: PadKind) -> Self {
        let nx = (size.x / STEP).round() as usize;
        let nz = (size.y / STEP).round() as usize;
        Self {
            center,
            size,
            nx,
            nz,
            base_y: if kind == PadKind::Lake {
                BASE_Y + 0.006
            } else {
                BASE_Y
            },
            depth: if kind == PadKind::Lake { 0.14 } else { 0.18 },
            kind,
            frost: vec![1.; (nx + 1) * (nz + 1)],
            mesh: Handle::default(),
        }
    }
    fn idx(&self, x: usize, z: usize) -> usize {
        z * (self.nx + 1) + x
    }
    fn point(&self, x: usize, z: usize) -> Vec2 {
        self.center - self.size * 0.5 + Vec2::new(x as f32, z as f32) * STEP
    }
    fn reset(&mut self) -> bool {
        let changed = self.frost.iter().any(|&a| a < 1.);
        self.frost.fill(1.);
        changed
    }
    fn ray_hit(&self, input: &TestFieldHeatInput) -> Option<Vec2> {
        let d = input.direction.try_normalize()?;
        if !input.origin.is_finite() || d.y >= -1e-4 {
            return None;
        }
        // Aim at the actual depth field, not the underlying water through ice.
        // Iteratively update horizontal intersection based on the nearest
        // immutable lattice sample; no displaced X/Z coordinates.
        let mut y = self.base_y + self.depth;
        let mut result = None;
        for _ in 0..4 {
            let t = (y - input.origin.y) / d.y;
            if !(0.0..=input.hit_limit()).contains(&t) {
                return None;
            }
            let p = input.origin + d * t;
            let q = Vec2::new(p.x, p.z);
            let local = (q - (self.center - self.size * 0.5)) / STEP;
            if local.x < 0. || local.y < 0. || local.x > self.nx as f32 || local.y > self.nz as f32
            {
                return None;
            }
            let x = (local.x.round() as usize).min(self.nx);
            let z = (local.y.round() as usize).min(self.nz);
            y = self.base_y + self.depth * self.frost[self.idx(x, z)];
            result = Some(q);
        }
        result
    }
    fn melt(&mut self, hit: Vec2, radius: f32, dt: f32) -> bool {
        if !hit.is_finite() || !radius.is_finite() || !dt.is_finite() || radius <= 0. || dt <= 0. {
            return false;
        }
        let radius = radius.clamp(0.02, 40.0);
        let r2 = radius * radius;
        let dt = dt.min(MAX_DT);
        let mut changed = false;
        for z in 0..=self.nz {
            for x in 0..=self.nx {
                let d2 = self.point(x, z).distance_squared(hit);
                if d2 > r2 {
                    continue;
                }
                // Localized inclusion and soft geometric shoulder. No values outside
                // the actual radius ever change, and no global alpha/dither holes.
                let falloff = (1. - d2 / r2).clamp(0., 1.);
                let i = self.idx(x, z);
                let next = (self.frost[i] - MELT_RATE * dt * (0.1 + 0.9 * falloff)).max(0.);
                changed |= next < self.frost[i];
                self.frost[i] = next;
            }
        }
        changed
    }
    fn mesh_data(&self) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u32>) {
        let mut p = Vec::with_capacity(self.frost.len());
        let mut n = Vec::with_capacity(self.frost.len());
        let mut c = Vec::with_capacity(self.frost.len());
        let mut indices = Vec::new();
        for z in 0..=self.nz {
            for x in 0..=self.nx {
                let q = self.point(x, z);
                let a = self.frost[self.idx(x, z)];
                // The zero-depth boundary is tucked 1mm below the immutable base to
                // avoid z-fighting without holes in the remaining opaque snow.
                let y = if a == 0. {
                    self.base_y - 0.001
                } else {
                    self.base_y + self.depth * a
                };
                p.push([q.x, y, q.y]);
                let dx = self.depth
                    * (self.frost[self.idx((x + 1).min(self.nx), z)]
                        - self.frost[self.idx(x.saturating_sub(1), z)])
                    / (2. * STEP);
                let dz = self.depth
                    * (self.frost[self.idx(x, (z + 1).min(self.nz))]
                        - self.frost[self.idx(x, z.saturating_sub(1))])
                    / (2. * STEP);
                n.push(
                    Vec3::new(-dx.clamp(-1., 1.), 1., -dz.clamp(-1., 1.))
                        .normalize()
                        .to_array(),
                );
                let tone = 0.965 + 0.035 * ((q.x * 2.7).sin() * (q.y * 2.1).cos());
                c.push(if self.kind == PadKind::Snow {
                    [tone, tone, tone, 1.]
                } else {
                    [0.87 * tone, 0.96 * tone, tone, 1.]
                });
            }
        }
        for z in 0..self.nz {
            for x in 0..self.nx {
                let a = self.idx(x, z);
                let b = self.idx(x + 1, z);
                let d = self.idx(x, z + 1);
                let e = self.idx(x + 1, z + 1);
                for tri in [[a, d, b], [b, d, e]] {
                    if tri.iter().any(|&id| self.frost[id] > 0.) {
                        indices.extend(tri.map(|v| v as u32));
                    }
                }
            }
        }
        // Close only the outer rim of the opaque layer. Interior triangles
        // share a single connected lattice and need no false vertical walls.
        let mut rim = Vec::new();
        for x in 0..self.nx {
            rim.push((self.idx(x, 0), self.idx(x + 1, 0), Vec3::NEG_Z));
            rim.push((self.idx(x + 1, self.nz), self.idx(x, self.nz), Vec3::Z));
        }
        for z in 0..self.nz {
            rim.push((self.idx(0, z + 1), self.idx(0, z), Vec3::NEG_X));
            rim.push((self.idx(self.nx, z), self.idx(self.nx, z + 1), Vec3::X));
        }
        for (a, b, normal) in rim {
            // Fixed perimeter vertex topology even after complete melt.
            let start = p.len() as u32;
            for i in [a, b] {
                p.push(p[i]);
                n.push(normal.to_array());
                c.push(c[i]);
            }
            for i in [a, b] {
                let mut q = p[i];
                q[1] = self.base_y - 0.001;
                p.push(q);
                n.push(normal.to_array());
                c.push(c[i]);
            }
            if self.frost[a] > 0. || self.frost[b] > 0. {
                indices.extend([start, start + 1, start + 2, start + 1, start + 3, start + 2]);
            }
        }
        (p, n, c, indices)
    }
    fn make_mesh(&self) -> Mesh {
        let (p, n, c, i) = self.mesh_data();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, c)
        .with_inserted_indices(Indices::U32(i))
    }
}
#[derive(Resource, Default)]
struct Pads(Vec<Pad>);
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TestFieldSnowUpdate;
pub fn install(app: &mut App) {
    app.init_resource::<TestFieldHeatInput>()
        .init_resource::<TestFieldSnowConfig>()
        .init_resource::<Pads>()
        .add_systems(Startup, spawn)
        .add_systems(Update, update.in_set(TestFieldSnowUpdate));
}
fn spawn(
    mut commands: Commands,
    config: Res<TestFieldSnowConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut pads: ResMut<Pads>,
) {
    for (center, size, kind) in [
        (config.ground_center, Vec2::new(8., 8.), PadKind::Snow),
        (config.lake_center, Vec2::new(12., 10.), PadKind::Lake),
    ] {
        if !center.is_finite() {
            continue;
        }
        let mut pad = Pad::new(center, size, kind);
        let base = mats.add(StandardMaterial {
            base_color: if kind == PadKind::Snow {
                Color::srgb(0.30, 0.45, 0.19)
            } else {
                Color::srgb(0.12, 0.43, 0.58)
            },
            perceptual_roughness: if kind == PadKind::Snow { 0.95 } else { 0.20 },
            metallic: if kind == PadKind::Lake { 0.13 } else { 0. },
            ..default()
        });
        // Water top remains fixed below opaque ice; same boat stays at its real
        // scene placement. Ground/ice use equivalent geometry, no water alpha.
        commands.spawn((
            Name::new(if kind == PadKind::Lake {
                "Testfeld: ruhiger See"
            } else {
                "Testfeld: Erde unter Schnee"
            }),
            Mesh3d(meshes.add(Cuboid::new(size.x, 0.025, size.y))),
            MeshMaterial3d(base),
            Transform::from_xyz(center.x, pad.base_y - 0.0125, center.y),
        ));
        let snow = mats.add(StandardMaterial {
            base_color: if kind == PadKind::Snow {
                Color::srgb(0.96, 0.97, 0.94)
            } else {
                Color::srgb(0.72, 0.87, 0.94)
            },
            perceptual_roughness: if kind == PadKind::Snow { 0.88 } else { 0.36 },
            alpha_mode: AlphaMode::Opaque,
            ..default()
        });
        pad.mesh = meshes.add(pad.make_mesh());
        commands.spawn((
            Name::new(if kind == PadKind::Lake {
                "Testfeld: schmelzendes Seeeis"
            } else {
                "Testfeld: schmelzender Schnee"
            }),
            Mesh3d(pad.mesh.clone()),
            MeshMaterial3d(snow),
            Transform::IDENTITY,
        ));
        pads.0.push(pad);
    }
}
fn update(
    input: Res<TestFieldHeatInput>,
    mut pads: ResMut<Pads>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let frame = *input;
    // The PreUpdate input writer owns the one-frame reset pulse; all
    // snow, shell and vegetation consumers must see the same value.
    let nearest = if frame.held && !frame.reset {
        let from = Vec2::new(frame.origin.x, frame.origin.z);
        pads.0
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.ray_hit(&frame).map(|h| (i, h, from.distance_squared(h))))
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, h, _)| (i, h))
    } else {
        None
    };
    for (i, pad) in pads.0.iter_mut().enumerate() {
        let changed = if frame.reset {
            pad.reset()
        } else if let Some((index, hit)) = nearest {
            index == i && pad.melt(hit, frame.radius_m, frame.dt_s)
        } else {
            false
        };
        if changed {
            if let Some(mut mesh) = meshes.get_mut(&pad.mesh) {
                *mesh = pad.make_mesh();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeatable_local_opaque_orthogonal_shrink_and_lake_reset() {
        for kind in [PadKind::Snow, PadKind::Lake] {
            let mut pad = Pad::new(Vec2::ZERO, Vec2::new(8., 8.), kind);
            let before = pad.mesh_data();
            let hit = pad
                .ray_hit(&TestFieldHeatInput {
                    origin: Vec3::new(0., 2., 0.),
                    ..default()
                })
                .unwrap();
            assert_eq!(hit, Vec2::ZERO);
            for _ in 0..10 {
                assert!(pad.melt(hit, 1., 0.15));
            }
            let after = pad.mesh_data();
            let center = pad.idx(pad.nx / 2, pad.nz / 2);
            assert_eq!(pad.frost[center], 0.);
            assert_eq!(pad.frost[0], 1.);
            assert_eq!(before.0[0], after.0[0]);
            assert!(after.0[center][1] < before.0[center][1]);
            assert!(after.2.iter().all(|c| c[3] == 1.));
            assert!(after.3.len() < before.3.len());
            for (a, b) in before.0.iter().zip(&after.0) {
                assert_eq!((a[0], a[2]), (b[0], b[2]));
            }
            assert!(pad.reset());
            assert_eq!(pad.mesh_data(), before);
        }
    }
}
