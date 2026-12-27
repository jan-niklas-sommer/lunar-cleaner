//! Two bounded native textured-by-shader quad meshes.
//! World-periodic deterministic particles, fade before any wrap or zone edge.
use super::{Validated, WeatherPresentation, smooth};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
#[derive(Clone, Copy, Debug)]
struct Drop {
    center_local: Vec3,
    center_world: Vec3,
    a: Vec3,
    b: Vec3,
    alpha: f32,
    shade: f32,
}
fn hash(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    (x >> 8) as f32 / 16777216.
}
fn wrapped(base: f64, center: f32, span: f64) -> f32 {
    ((base - center as f64 + span * 0.5).rem_euclid(span) - span * 0.5) as f32
}
fn point(s: &WeatherPresentation, v: Validated, rain: bool, n: usize) -> Option<Drop> {
    let i = &s.input;
    let seed = (n as u32).wrapping_mul(0x9e3779b9) ^ (if rain { 0x3cdbe4cf } else { 0x197e1557 });
    let rnd = |k: u32| hash(seed.wrapping_add(k.wrapping_mul(0x85ebca6b)));
    let strength =
        (if rain { i.ice_rain } else { i.snow }) * (if s.reduced_motion { 0.62 } else { 1. });
    let activation = smooth(rnd(7) - 0.06, rnd(7) + 0.06, strength);
    if activation < 0.003 {
        return None;
    }
    let speed = if rain {
        8.0 + 4.4 * rnd(3)
    } else {
        0.55 + 1.25 * rnd(3)
    };
    let time = v.time;
    // The field lives in explicit tangent coordinates, not screen coordinates.
    // Nearest periodic copy follows camera without reseeding. Fades before wraps.
    let span = 26.;
    let vertical = 20.;
    let dx = wrapped(
        rnd(0) as f64 * span + v.wind_local.x as f64 * time,
        v.camera_local.x,
        span,
    );
    let dz = wrapped(
        rnd(1) as f64 * span + v.wind_local.z as f64 * time,
        v.camera_local.z,
        span,
    );
    let dy = wrapped(
        rnd(2) as f64 * vertical + (v.wind_local.y - speed) as f64 * time,
        v.camera_local.y,
        vertical,
    );
    let delta = Vec3::new(dx, dy, dz);
    let p = v.camera_local + delta;
    let g = s.geometry;
    if p.x.abs() >= g.half_east_m || p.z.abs() >= g.half_south_m {
        return None;
    }
    let local_ground = g.surface_y(p.x, p.z);
    let edge = (1. - smooth(0.73, 1., dx.abs() / (span * 0.5) as f32))
        * (1. - smooth(0.73, 1., dz.abs() / (span * 0.5) as f32))
        * (1. - smooth(0.73, 1., dy.abs() / (vertical * 0.5) as f32));
    let zone = (1. - smooth(0.80, 1., p.x.abs() / g.half_east_m))
        * (1. - smooth(0.80, 1., p.z.abs() / g.half_south_m));
    let near = smooth(0.60, 1.8, delta.length());
    let world = s.input.origin_world + v.vector_world(p);
    let mut velocity = v.vector_world(v.wind_local - Vec3::Y * speed);
    if velocity.length_squared() < 1e-8 {
        velocity = -v.frame.up;
    }
    let (axis1, axis2) = if rain {
        let dir = velocity.normalize();
        let to_cam = (i.camera_world - world).normalize_or_zero();
        let side = dir.cross(to_cam).try_normalize().unwrap_or(v.right);
        (
            side * (0.018 + 0.015 * rnd(4)),
            dir * (0.18 + 0.40 * rnd(5)),
        )
    } else {
        let angle = rnd(4) * std::f32::consts::TAU
            + ((time * 0.37).rem_euclid(std::f64::consts::TAU) as f32);
        let (si, co) = angle.sin_cos();
        let size = 0.027 + 0.086 * rnd(5).powf(1.7);
        (
            (v.right * co + v.view_up * si) * size,
            (-v.right * si + v.view_up * co) * size,
        )
    };
    let margin = axis1.length() + axis2.length();
    // Discard entire geometric primitive before it can intersect the spherical ground.
    let contact = smooth(margin + 0.04, margin + 0.65, p.y - local_ground);
    let alpha = activation
        * edge
        * zone
        * near
        * contact
        * (if rain { 0.83 } else { 0.96 })
        * (0.62 + 0.38 * rnd(6));
    if alpha < 0.003 {
        return None;
    }
    Some(Drop {
        center_local: p,
        center_world: world,
        a: axis1,
        b: axis2,
        alpha,
        shade: rnd(6),
    })
}
struct Builder {
    p: Vec<[f32; 3]>,
    n: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    rgba: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl Builder {
    fn new(cap: usize) -> Self {
        Self {
            p: Vec::with_capacity(cap * 4),
            n: Vec::with_capacity(cap * 4),
            uv: Vec::with_capacity(cap * 4),
            rgba: Vec::with_capacity(cap * 4),
            idx: Vec::with_capacity(cap * 6),
        }
    }
    fn quad(&mut self, c: Vec3, a: Vec3, b: Vec3, color: [f32; 4]) {
        let k = self.p.len() as u32;
        self.p
            .extend([c - a - b, c + a - b, c + a + b, c - a + b].map(|v| v.to_array()));
        let normal = a.cross(b).normalize_or(Vec3::Y).to_array();
        self.n.extend([normal; 4]);
        self.uv.extend([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]);
        self.rgba.extend([color; 4]);
        self.idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
        // Both normal-facing sides without duplicating triangles: the shader
        // mesh normals/vertices face the actual camera; see custom orientation.
    }
    fn finish(self) -> Mesh {
        let mut m = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.p);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.n);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.rgba);
        m.insert_indices(Indices::U32(self.idx));
        m
    }
}
pub(crate) fn empty_mesh() -> Mesh {
    let mut b = Builder::new(1);
    b.quad(Vec3::ZERO, Vec3::X * 0.01, Vec3::Y * 0.01, [0., 0., 0., 0.]);
    b.finish()
}
pub(crate) fn build(s: &WeatherPresentation, v: Validated, rain: bool) -> (Mesh, usize, usize) {
    let cap = s.quality.capacity();
    let cap = if rain { cap.1 } else { cap.0 };
    let mut b = Builder::new(cap);
    let mut count = 0;
    let mut excluded = 0;
    for n in 0..cap {
        let Some(mut p) = point(s, v, rain, n) else {
            continue;
        };
        if s.input
            .shelters
            .iter()
            .any(|o| o.excludes(p.center_local, p.a.length() + p.b.length()))
        {
            excluded += 1;
            continue;
        }
        if p.a.cross(p.b).dot(s.input.camera_world - p.center_world) < 0. {
            p.a = -p.a;
        }
        let color = if rain {
            [0.47 + 0.15 * p.shade, 0.80, 1.14, p.alpha]
        } else {
            [0.76 + 0.22 * p.shade, 0.89 + 0.11 * p.shade, 1.0, p.alpha]
        };
        b.quad(p.center_world, p.a, p.b, color);
        count += 1;
    }
    if count == 0 {
        return (empty_mesh(), 0, excluded);
    }
    (b.finish(), count, excluded)
}
#[cfg(test)]
mod tests {
    use super::super::ShelterBox;
    use super::*;
    #[test]
    fn deterministic_caps_shelter_and_freeze() {
        let mut s = WeatherPresentation {
            enabled: true,
            ..default()
        };
        s.input.snow = 1.;
        s.input.ice_rain = 1.;
        s.input.camera_world = Vec3::new(0., 5., 0.);
        let v = s.validated().unwrap();
        let (_, n, _) = build(&s, v, false);
        assert!(n > 100 && n <= s.quality.capacity().0);
        let a = point(&s, v, false, 12).map(|p| p.center_local);
        let b = point(&s, v, false, 12).map(|p| p.center_local);
        assert_eq!(a, b);
        s.reduced_motion = true;
        s.input.visual_time_s = 3.;
        let a = point(&s, s.validated().unwrap(), false, 30).map(|p| p.center_local);
        s.input.visual_time_s = 9.;
        let b = point(&s, s.validated().unwrap(), false, 30).map(|p| p.center_local);
        assert_eq!(a, b);
        s.input.shelters = vec![ShelterBox {
            center_local: Vec3::new(0., 5., 0.),
            half_extents: Vec3::splat(30.),
        }];
        let (_, n, x) = build(&s, s.validated().unwrap(), false);
        assert_eq!(n, 0);
        assert!(x > 0);
    }
}
