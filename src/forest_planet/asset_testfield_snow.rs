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
        self.contact
            .map_or(reach, |p| reach.min(self.origin.distance(p) + 0.12))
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
    /// [xmin,xmax,zmin,zmax] of the actual catalog field.
    pub ground_bounds: [f32; 4],
    pub lake_center: Vec2,
}
impl Default for TestFieldSnowConfig {
    fn default() -> Self {
        Self {
            ground_center: Vec2::new(-8., 12.),
            ground_bounds: [-55., 55., -160., 160.],
            lake_center: Vec2::new(8., 12.),
        }
    }
}
/// Exact isolated planar scalar field: each shared node has one depth. It
/// shrinks only along the underlying plane's +Y normal, never by alpha.
const STEP: f32 = 0.25;
const CHUNK_M: f32 = 16.;
/// Dedicated 4m square at the catalog snow station: tiny Atem footprint can
/// hit any point without enlarging its radius. Matching fine strips share seams.
const FINE_STEP: f32 = 0.035;
const FINE_HALF: f32 = 2.;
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
        Self::with_steps(center, size, kind, Vec2::splat(STEP))
    }
    fn with_steps(center: Vec2, size: Vec2, kind: PadKind, steps: Vec2) -> Self {
        let nx = (size.x / steps.x).ceil().max(1.) as usize;
        let nz = (size.y / steps.y).ceil().max(1.) as usize;
        Self {
            center,
            size,
            nx,
            nz,
            base_y: if kind == PadKind::Lake {
                BASE_Y + 0.006
            } else {
                0.
            },
            depth: if kind == PadKind::Lake { 0.14 } else { 0.11 },
            kind,
            frost: vec![1.; (nx + 1) * (nz + 1)],
            mesh: Handle::default(),
        }
    }
    fn idx(&self, x: usize, z: usize) -> usize {
        z * (self.nx + 1) + x
    }
    fn point(&self, x: usize, z: usize) -> Vec2 {
        self.center - self.size * 0.5
            + self.size * Vec2::new(x as f32 / self.nx as f32, z as f32 / self.nz as f32)
    }
    fn grid(&self, q: Vec2) -> Option<Vec2> {
        let v = (q - (self.center - self.size * 0.5)) / self.size
            * Vec2::new(self.nx as f32, self.nz as f32);
        (v.x >= -0.001
            && v.y >= -0.001
            && v.x <= self.nx as f32 + 0.001
            && v.y <= self.nz as f32 + 0.001)
            .then(|| v.clamp(Vec2::ZERO, Vec2::new(self.nx as f32, self.nz as f32)))
    }
    fn height(&self, q: Vec2) -> Option<f32> {
        let v = self.grid(q)?;
        let x = (v.x.floor() as usize).min(self.nx - 1);
        let z = (v.y.floor() as usize).min(self.nz - 1);
        let fx = v.x - x as f32;
        let fz = v.y - z as f32;
        let h = |i: usize| {
            let a = self.frost[i];
            if a == 0. {
                self.base_y - 0.001
            } else {
                self.base_y + self.depth * a
            }
        };
        let a = h(self.idx(x, z));
        let b = h(self.idx(x + 1, z));
        let d = h(self.idx(x, z + 1));
        let e = h(self.idx(x + 1, z + 1));
        Some(if fx + fz <= 1. {
            a + (b - a) * fx + (d - a) * fz
        } else {
            e + (d - e) * (1. - fx) + (b - e) * (1. - fz)
        })
    }
    fn overlaps(&self, q: Vec2, r: f32) -> bool {
        let half = self.size * 0.5;
        let nearest = q.clamp(self.center - half, self.center + half);
        nearest.distance_squared(q) <= r * r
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
            y = self.height(q)?;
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
                    / (2. * self.size.x / self.nx as f32);
                let dz = self.depth
                    * (self.frost[self.idx(x, (z + 1).min(self.nz))]
                        - self.frost[self.idx(x, z.saturating_sub(1))])
                    / (2. * self.size.y / self.nz as f32);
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
        // Catalog chunks must share the same top surface with no internal skirts.
        if self.kind == PadKind::Snow {
            return (p, n, c, indices);
        }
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
/// Split along the lake's exact authored rectangle first, then into bounded
/// chunks; no ground snow triangle can cover the separate water/ice surface.
fn ground_pads(bounds: [f32; 4], lake: Vec2, fine: Vec2) -> Vec<Pad> {
    let [xmin, xmax, zmin, zmax] = bounds;
    if bounds.iter().any(|v| !v.is_finite())
        || xmax <= xmin
        || zmax <= zmin
        || xmax - xmin > 512.
        || zmax - zmin > 512.
    {
        return Vec::new();
    }
    let lmin = lake - Vec2::new(6., 5.);
    let lmax = lake + Vec2::new(6., 5.);
    let fmin = fine - Vec2::splat(FINE_HALF);
    let fmax = fine + Vec2::splat(FINE_HALF);
    fn split(lo: f32, hi: f32, marks: [f32; 4]) -> Vec<f32> {
        let mut cuts = vec![lo, hi];
        for p in marks {
            if p > lo && p < hi {
                cuts.push(p);
            }
        }
        cuts.sort_by(f32::total_cmp);
        cuts.dedup();
        let mut out = vec![lo];
        for pair in cuts.windows(2) {
            let n = ((pair[1] - pair[0]) / CHUNK_M).ceil().max(1.) as usize;
            for i in 1..=n {
                out.push(if i == n {
                    pair[1]
                } else {
                    pair[0] + (pair[1] - pair[0]) * i as f32 / n as f32
                });
            }
        }
        out
    }
    let xs = split(xmin, xmax, [lmin.x, lmax.x, fmin.x, fmax.x]);
    let zs = split(zmin, zmax, [lmin.y, lmax.y, fmin.y, fmax.y]);
    let mut pads = Vec::new();
    for x in xs.windows(2) {
        for z in zs.windows(2) {
            let lo = Vec2::new(x[0], z[0]);
            let hi = Vec2::new(x[1], z[1]);
            let center = (lo + hi) * 0.5;
            if center.x > lmin.x && center.x < lmax.x && center.y > lmin.y && center.y < lmax.y {
                continue;
            }
            let steps = Vec2::new(
                if center.x > fmin.x && center.x < fmax.x {
                    FINE_STEP
                } else {
                    STEP
                },
                if center.y > fmin.y && center.y < fmax.y {
                    FINE_STEP
                } else {
                    STEP
                },
            );
            // Along a shared edge every adjacent chunk uses the same axis
            // partition: no coarse/fine T junctions, no overlapping pad.
            pads.push(Pad::with_steps(center, hi - lo, PadKind::Snow, steps));
        }
    }
    pads
}
fn spawn(
    mut commands: Commands,
    config: Res<TestFieldSnowConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut pads: ResMut<Pads>,
) {
    let snow = mats.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.97, 0.94),
        perceptual_roughness: 0.88,
        alpha_mode: AlphaMode::Opaque,
        ..default()
    });
    let ice = mats.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.87, 0.94),
        perceptual_roughness: 0.36,
        alpha_mode: AlphaMode::Opaque,
        ..default()
    });
    let water = mats.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.43, 0.58),
        perceptual_roughness: 0.20,
        metallic: 0.13,
        ..default()
    });
    let mut planned = ground_pads(
        config.ground_bounds,
        config.lake_center,
        config.ground_center,
    );
    let coverage: f32 = planned.iter().map(|p| p.size.x * p.size.y).sum();
    let chunks = planned.len();
    if config.lake_center.is_finite() {
        let lake = Pad::new(config.lake_center, Vec2::new(12., 10.), PadKind::Lake);
        commands.spawn((
            Name::new("Testfeld: ruhiger See"),
            Mesh3d(meshes.add(Cuboid::new(lake.size.x, 0.025, lake.size.y))),
            MeshMaterial3d(water),
            Transform::from_xyz(lake.center.x, lake.base_y - 0.0125, lake.center.y),
        ));
        planned.push(lake);
    }
    for mut pad in planned {
        pad.mesh = meshes.add(pad.make_mesh());
        commands.spawn((
            Name::new(if pad.kind == PadKind::Lake {
                "Testfeld: schmelzendes Seeeis"
            } else {
                "Testfeld: schmelzender Schnee"
            }),
            Mesh3d(pad.mesh.clone()),
            MeshMaterial3d(if pad.kind == PadKind::Lake {
                ice.clone()
            } else {
                snow.clone()
            }),
            Transform::IDENTITY,
        ));
        pads.0.push(pad);
    }
    println!(
        "E286_GROUND_SNOW bounds={:?} coverage_m2={:.2} chunks={} mesh_count={} fine_center={:?} fine_step_m={}",
        config.ground_bounds,
        coverage,
        chunks,
        pads.0.len(),
        config.ground_center,
        FINE_STEP
    );
}
fn update(
    input: Res<TestFieldHeatInput>,
    mut pads: ResMut<Pads>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut first_heat: Local<bool>,
) {
    let frame = *input;
    // Actual nearest geometry contact from the tool is authoritative. A branch,
    // roof or bare ground cannot heat a snow chunk through another surface.
    let nearest = if frame.held && !frame.reset {
        if let Some(contact) = frame.contact.filter(|p| p.is_finite()) {
            let q = Vec2::new(contact.x, contact.z);
            pads.0
                .iter()
                .filter_map(|p| p.height(q).map(|h| (p.kind, q, (h - contact.y).abs())))
                .filter(|v| v.2 < 0.035)
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(kind, q, _)| (kind, q))
        } else {
            let from = Vec2::new(frame.origin.x, frame.origin.z);
            pads.0
                .iter()
                .filter_map(|p| {
                    p.ray_hit(&frame)
                        .map(|q| (p.kind, q, from.distance_squared(q)))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(kind, q, _)| (kind, q))
        }
    } else {
        None
    };
    // Every chunk touched by the same pulse uses the identical world-space
    // centre/rate. Boundary lattice values remain equal, no seams or global melt.
    let mut changed_chunks = 0usize;
    let mut restored_samples = 0usize;
    for pad in &mut pads.0 {
        let changed = if frame.reset {
            restored_samples += pad.frost.iter().filter(|v| **v < 1.).count();
            pad.reset()
        } else if let Some((kind, hit)) = nearest {
            kind == pad.kind
                && pad.overlaps(hit, frame.radius_m)
                && pad.melt(hit, frame.radius_m, frame.dt_s)
        } else {
            false
        };
        if changed {
            changed_chunks += 1;
            if let Some(mut mesh) = meshes.get_mut(&pad.mesh) {
                *mesh = pad.make_mesh();
            }
        }
    }
    if frame.reset {
        println!(
            "E286_SNOW_RESET restored_samples={} restored_chunks={}",
            restored_samples, changed_chunks
        );
        *first_heat = false;
    } else if changed_chunks > 0 && !*first_heat {
        println!(
            "E286_SNOW_FIRST_HEAT contact={:?} chunks={} radius_m={:.3}",
            frame.contact, changed_chunks, frame.radius_m
        );
        *first_heat = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_field_lake_exclusion_and_seam() {
        let mut pads = ground_pads([-55., 55., -160., 160.], Vec2::ZERO, Vec2::new(-8., 12.));
        let area: f32 = pads.iter().map(|p| p.size.x * p.size.y).sum();
        assert!((area - (110. * 320. - 120.)).abs() < 0.1);
        assert!(pads.len() < 400);
        let a = pads
            .iter()
            .position(|p| p.center.x < -6. && p.center.y < -5.)
            .unwrap();
        let seam = pads[a].center + Vec2::new(pads[a].size.x * 0.5, 0.);
        let hit_count = pads.iter().filter(|p| p.grid(seam).is_some()).count();
        assert!(hit_count >= 2);
        for p in &mut pads {
            if p.overlaps(seam, 1.) {
                p.melt(seam, 1., 0.15);
            }
        }
        let heights: Vec<_> = pads.iter().filter_map(|p| p.height(seam)).collect();
        assert!(heights.windows(2).all(|w| (w[0] - w[1]).abs() < 0.00001));
        assert!(pads.iter().all(|p| p.grid(Vec2::ZERO).is_none()));
        assert!(pads.iter().any(|p| p.grid(Vec2::new(0., -50.)).is_some()));
        for p in &mut pads {
            p.reset();
            assert!(p.frost.iter().all(|v| *v == 1.));
        }
    }
    #[test]
    fn tiny_atem_arbitrary_subcell_hit_and_reset() {
        let centre = Vec2::new(-8., 12.);
        let mut pads = ground_pads([-55., 55., -160., 160.], Vec2::new(8., 12.), centre);
        let pad = pads.iter_mut().find(|p| p.grid(centre).is_some()).unwrap();
        assert!(pad.size.x / pad.nx as f32 <= FINE_STEP && pad.size.y / pad.nz as f32 <= FINE_STEP);
        let hit = pad.point(pad.nx / 2, pad.nz / 2)
            + Vec2::new(
                0.5 * pad.size.x / pad.nx as f32,
                0.5 * pad.size.y / pad.nz as f32,
            );
        let radius = (0.01f32 / std::f32::consts::PI).sqrt();
        let before = pad.mesh_data();
        assert!(pad.melt(hit, radius, 0.15));
        for z in 0..=pad.nz {
            for x in 0..=pad.nx {
                if pad.point(x, z).distance(hit) > radius {
                    assert_eq!(pad.frost[pad.idx(x, z)], 1.);
                }
            }
        }
        assert!(pad.height(hit).unwrap() < 0.11);
        assert!(pad.reset());
        assert_eq!(pad.mesh_data(), before);
    }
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
