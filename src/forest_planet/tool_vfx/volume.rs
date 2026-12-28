//! Dynamic world-space cross sections. Each outlet owns one triangle mesh.
//! An optional plane clips the whole plume, including the small detached parts.
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(super) struct Jet {
    pub row: usize,
    pub start: Vec3,
    pub end: Vec3,
    pub dir: Vec3,
    pub side: Vec3,
    pub up: Vec3,
    pub radius: f32,
    pub age: f32,
    pub alpha: f32,
    pub quality: u8,
    pub reduced: bool,
    pub normal: Option<Vec3>,
    pub hot: bool,
    pub flash: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Ring {
    pub center: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub color: [f32; 4],
}

#[derive(Default)]
pub(super) struct Sculpt {
    plane: Option<(Vec3, Vec3)>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Sculpt {
    pub fn reset(&mut self, plane: Option<(Vec3, Vec3)>) {
        self.plane = plane;
        self.positions.clear();
        self.normals.clear();
        self.colors.clear();
        self.indices.clear();
    }

    pub fn mesh() -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new())
        .with_inserted_indices(Indices::U32(Vec::new()))
    }

    pub fn bounds(&self) -> Option<Aabb> {
        Aabb::enclosing(self.positions.iter().copied().map(Vec3::from_array))
    }

    // Recycle the previous frame's CPU buffers, even when the tool changes.
    pub fn upload(&mut self, mesh: &mut Mesh) {
        use std::mem::swap;
        if let Some(VertexAttributeValues::Float32x3(v)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            swap(v, &mut self.positions);
        }
        if let Some(VertexAttributeValues::Float32x3(v)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        {
            swap(v, &mut self.normals);
        }
        if let Some(VertexAttributeValues::Float32x4(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            swap(v, &mut self.colors);
        }
        if let Some(Indices::U32(v)) = mesh.indices_mut() {
            swap(v, &mut self.indices);
        }
    }

    /// Build smooth, elliptic sections along a curved spine. Both handednesses
    /// occur in the emitter frames, so choose the winding per strip.
    pub fn loft(&mut self, steps: usize, sides: usize, f: impl Fn(f32) -> Ring) {
        self.loft_surface(steps, sides, f, |ring, _, _| ring.color);
    }

    /// The closed seam shares one set of vertices. The optional surface
    /// coordinates follow the same cross section through every deformation.
    pub fn loft_surface(
        &mut self,
        steps: usize,
        sides: usize,
        f: impl Fn(f32) -> Ring,
        surface: impl Fn(&Ring, f32, f32) -> [f32; 4],
    ) {
        let mut ring = f(0.);
        let mut prev = ring;
        let (sin, cos) = (TAU / sides as f32).sin_cos();
        for row in 0..=steps {
            let next = if row < steps {
                f((row + 1) as f32 / steps as f32)
            } else {
                ring
            };
            let base = self.positions.len() as u32;
            let mut c = 1.;
            let mut s = 0.;
            let flip = ring.u.cross(ring.v).dot(next.center - prev.center) < 0.;
            for i in 0..sides {
                let radial = ring.u * c + ring.v * s;
                let tangent = ring.v * c - ring.u * s;
                let along =
                    next.center - prev.center + (next.u - prev.u) * c + (next.v - prev.v) * s;
                let mut n = tangent
                    .cross(along)
                    .normalize_or(radial.normalize_or(Vec3::Y));
                if n.dot(radial) < 0. {
                    n = -n;
                }
                let mut p = ring.center + radial;
                if let Some((point, normal)) = self.plane {
                    // A tiny stand-off prevents coplanar shimmer at the wall.
                    p += normal * ((point - p).dot(normal) + 0.001).max(0.);
                }
                self.positions.push(p.to_array());
                self.normals.push(n.to_array());
                self.colors.push(surface(&ring, c, s));
                if row < steps {
                    let a = base + i as u32;
                    let b = base + ((i + 1) % sides) as u32;
                    let d = a + sides as u32;
                    let e = b + sides as u32;
                    self.indices.extend_from_slice(&if flip {
                        [a, d, b, b, d, e]
                    } else {
                        [a, b, d, b, e, d]
                    });
                }
                (c, s) = (c * cos - s * sin, c * sin + s * cos);
            }
            prev = ring;
            ring = next;
        }
    }

    pub fn oval(&mut self, center: Vec3, u: Vec3, v: Vec3, w: Vec3, color: [f32; 4]) {
        self.loft(12, 18, |t| {
            let (z, r) = ((t - 0.5) * PI).sin_cos();
            Ring {
                center: center + w * z,
                u: u * r.max(0.),
                v: v * r.max(0.),
                color,
            }
        });
    }

    fn spindle(&mut self, a: Vec3, b: Vec3, r: f32, color: [f32; 4], drop: bool) {
        let Some(axis) = (b - a).try_normalize() else {
            return;
        };
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let (steps, sides) = if drop { (9, 12) } else { (4, 7) };
        self.loft(steps, sides, |t| {
            let w = (4. * t * (1. - t)).sqrt() * r * if drop { 0.27 + t * 1.28 } else { 1. };
            Ring {
                center: a.lerp(b, t),
                u: u * w,
                v: v * w,
                color,
            }
        });
    }

    pub fn drop(&mut self, a: Vec3, b: Vec3, r: f32, color: [f32; 4]) {
        self.spindle(a, b, r, color, true);
    }
    pub fn line(&mut self, a: Vec3, b: Vec3, r: f32, color: [f32; 4]) {
        self.spindle(a, b, r, color, false);
    }
}

/// Steam lobes and melt droplets share 16 prebuilt world-space frames.
/// Instances keep the original receipt pool, rise, lifetime and radius.
pub(crate) fn melt_mesh(steam: bool, frame: usize) -> Mesh {
    let mut m = Sculpt::default();
    let t = frame as f32 / 15.;
    for i in 0..if steam { 4 } else { 9 } {
        let k = i as f32;
        let a = k * 2.4;
        let d = Vec3::new(a.sin(), 0., a.cos());
        if steam {
            let r = (0.12 + 0.19 * t) * (1. - 0.1 * k);
            let center = d * (0.085 + 0.15 * t) + Vec3::Y * (0.08 * k - 0.33 + t * 0.1);
            m.oval(
                center,
                Vec3::X * r,
                Vec3::Y * r * 1.14,
                Vec3::Z * r,
                [0.83, 0.93, 1., 0.17 * (1. - t)],
            );
        } else {
            let p =
                d * (0.08 + 0.38 * t) + Vec3::Y * ((1.2 + 0.33 * a.cos()) * t * (1. - t) - 0.16);
            let axis = d * 0.025 + Vec3::Y * (0.066 * (1. - 2. * t));
            m.drop(
                p - axis,
                p + axis,
                0.022 * (1. - 0.7 * t),
                [0.64, 0.9, 1., 0.78 * (1. - t)],
            );
        }
    }
    let mut mesh = Sculpt::mesh();
    m.upload(&mut mesh);
    mesh
}

#[cfg(test)]
mod tests {
    use super::super::{IDS, flames, mist, molten};
    use super::*;

    fn specimen(row: usize) -> Jet {
        Jet {
            row,
            start: Vec3::Z,
            end: Vec3::ZERO,
            dir: Vec3::NEG_Z,
            side: Vec3::X,
            up: Vec3::Y,
            radius: 0.065,
            age: 0.061,
            alpha: 1.,
            quality: 3,
            reduced: false,
            hot: false,
            flash: 0.,
            normal: Some(Vec3::new(0.7, 0.2, 0.6).normalize()),
        }
    }

    #[test]
    fn all_stages_have_depth_and_respect_oblique_walls() {
        let mut m = Sculpt::default();
        for row in 0..IDS.len() {
            for (quality, hot) in (1..=3).flat_map(|q| [(q, false), (q, true)]) {
                let j = Jet {
                    quality,
                    hot,
                    flash: if hot { 1. } else { 0. },
                    reduced: quality == 1,
                    ..specimen(row)
                };
                let normal = j.normal.unwrap();
                m.reset(Some((j.end, normal)));
                match row {
                    0 | 1 => mist::emit(&mut m, &j),
                    2..=8 => flames::emit(&mut m, &j),
                    _ => molten::emit(&mut m, &j),
                }
                let bounds = m.bounds().unwrap();
                assert!(
                    bounds.half_extents.min_element() > 0.0001,
                    "flat {}",
                    IDS[row]
                );
                assert!(
                    m.positions.len() < 8192,
                    "{} generated {} vertices",
                    IDS[row],
                    m.positions.len()
                );
                assert!(
                    m.positions
                        .iter()
                        .all(|&p| Vec3::from_array(p).dot(normal) >= 0.0009)
                );
                assert!(
                    m.normals
                        .iter()
                        .all(|&n| Vec3::from_array(n).is_normalized())
                );
                assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
                assert!(m.colors.iter().flatten().all(|c| c.is_finite()));
            }
        }
    }

    #[test]
    fn lava_gun_keeps_a_thick_core_and_casts_occasional_side_clumps() {
        let mut m = Sculpt::default();
        let base = Jet {
            normal: None,
            radius: 0.20,
            start: Vec3::Z * 4.,
            ..specimen(9)
        };
        let mut quiet = false;
        let mut detached = false;
        for tick in 0..48 {
            let j = Jet {
                age: tick as f32 / 30.,
                ..base
            };
            m.reset(None);
            molten::emit(&mut m, &j);
            let lateral = m.positions.iter().map(|p| p[0].abs()).fold(0., f32::max);
            quiet |= lateral < j.radius * 1.1;
            detached |= lateral > j.radius * 1.7;
            // Each middle slice has a dense body even between the travelling lobes.
            for step in 1..9 {
                let z = 4. * step as f32 / 10.;
                let (lo, hi) = m
                    .positions
                    .iter()
                    .filter(|p| (p[2] - z).abs() < 0.06)
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                        (lo.min(p[0]), hi.max(p[0]))
                    });
                assert!(
                    hi - lo > 0.70 * j.radius,
                    "pinched liquid at t={} z={z}",
                    j.age
                );
            }
            assert!(m.colors.iter().all(|c| c.iter().all(|v| v.is_finite())));
        }
        assert!(quiet && detached);
    }

    #[test]
    fn flame_contact_adds_outward_curls_displaced_along_the_surface() {
        let mut m = Sculpt::default();
        for row in 2..=8 {
            let j = Jet {
                normal: None,
                quality: 1,
                ..specimen(row)
            };
            flames::emit(&mut m, &j);
            let free_count = m.positions.len();
            // The narrow blue storm flame has half the mantle width of
            // other burners. Compare each contact to its own unimpeded tip.
            let free_tip = m
                .positions
                .iter()
                .copied()
                .map(Vec3::from_array)
                .filter(|p| p.z <= j.radius)
                .map(|p| p.xy().length())
                .fold(0., f32::max);
            m.reset(Some((j.end, Vec3::Z)));
            flames::emit(
                &mut m,
                &Jet {
                    normal: Some(Vec3::Z),
                    ..j
                },
            );
            let curls = &m.positions[free_count..];
            assert!(curls.len() > 90);
            assert!(
                curls.iter().any(|&p| {
                    let v = Vec3::from_array(p);
                    v.xy().length() > free_tip && v.z > j.radius * 0.2 && v.z < j.radius
                }),
                "no lateral rebound for {}",
                IDS[row]
            );
            m.reset(None);
        }
    }

    #[test]
    fn flint_emits_only_short_chips_at_the_strike() {
        let mut m = Sculpt::default();
        let mut j = specimen(1);
        mist::emit(&mut m, &j);
        assert!(!m.positions.is_empty());
        assert!(
            m.positions
                .iter()
                .all(|&p| Vec3::from_array(p).distance(j.start) < 0.3)
        );
        m.reset(None);
        j.age = 0.25;
        mist::emit(&mut m, &j);
        assert!(m.positions.is_empty());
    }
}
