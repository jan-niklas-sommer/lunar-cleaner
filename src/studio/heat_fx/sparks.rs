//! Bounded deterministic native spark trajectories in absolute coordinates.
//! No gameplay collisions/hits: just fade before entering the supplied solid planes.
use super::{ConfirmedContact, ContactPlane, HeatOwner, HeatPresentation};
use bevy::{
    asset::RenderAssetUsages,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

#[derive(Clone, Copy)]
pub(super) struct Spark {
    pub owner: HeatOwner,
    origin: DVec3,
    normal: ContactPlane,
    floor: Option<ContactPlane>,
    velocity: Vec3,
    gravity: Vec3,
    life: f32,
    pub age: f32,
    width: f32,
    phase: f32,
}
fn rnd(mut x: u64) -> f32 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    (x >> 40) as f32 / 16777216.
}
pub(super) struct Burst {
    owner: HeatOwner,
    event: ConfirmedContact,
    n: Vec3,
    tangent: Vec3,
    side: Vec3,
    up: Vec3,
    load: f32,
}
impl Burst {
    pub fn new(owner: HeatOwner, event: ConfirmedContact, load: f32) -> Option<Self> {
        let plane = event.plane.valid()?;
        let n = plane.normal;
        let up = event.radial_up.try_normalize()?;
        if !event.ejection.is_finite() {
            return None;
        }
        let tangent = (event.ejection - n * n.dot(event.ejection))
            .try_normalize()
            .unwrap_or(n.any_orthonormal_vector());
        let side = n.cross(tangent).try_normalize()?;
        let floor = match event.floor {
            None => None,
            Some(f) => Some(f.valid()?),
        };
        let event = ConfirmedContact {
            plane,
            floor,
            ..event
        };
        Some(Self {
            owner,
            event,
            n,
            tangent,
            side,
            up,
            load,
        })
    }
    pub fn spark(&self, i: usize) -> Spark {
        let seed = self.owner.source.wrapping_mul(0x9e3779b97f4a7c15)
            ^ self.owner.device.wrapping_mul(0x85ebca6b)
            ^ self.event.serial.wrapping_mul(0xd6e8feb86659fd93)
            ^ (i as u64).wrapping_mul(0xa0761d6478bd642f);
        let r = |k: u64| rnd(seed.wrapping_add(k.wrapping_mul(0x9e3779b97f4a7c15)));
        // A cone of hot filings, varying speed/size, never omnidirectional confetti.
        let v = (self.tangent * (0.55 + 1.05 * r(0))
            + self.side * ((r(1) * 2. - 1.) * 0.48)
            + self.n * (0.55 + 1.35 * r(2)))
            * (0.55 + 0.45 * self.load);
        let width = (0.0009 + 0.0018 * r(3)) * (0.75 + 0.25 * self.load);
        Spark {
            owner: self.owner,
            origin: self.event.plane.point + self.n.as_dvec3() * 0.008,
            normal: self.event.plane,
            floor: self.event.floor,
            velocity: v,
            gravity: -self.up * 7.0,
            life: 0.25 + 0.33 * r(4),
            age: 0.,
            width,
            phase: r(5),
        }
    }
}
impl Spark {
    fn at(self, t: f32) -> DVec3 {
        self.origin + (self.velocity * t + self.gravity * (0.5 * t * t)).as_dvec3()
    }
    fn clearance(self, p: DVec3) -> f64 {
        self.floor.map_or(self.normal.clearance(p), |f| {
            self.normal.clearance(p).min(f.clearance(p))
        })
    }
    pub fn alive(self) -> bool {
        self.age < self.life && self.clearance(self.at(self.age)) > (self.width * 0.5) as f64
    }
}
pub(super) fn empty_mesh() -> Mesh {
    // Hidden transparent seed geometry, stable attribute layout for first upload.
    mesh(
        vec![
            [0., 0., 0.],
            [0.001, 0., 0.],
            [0.001, 0.001, 0.],
            [0., 0.001, 0.],
        ],
        vec![[0., 0., 1.]; 4],
        vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
        vec![[0.; 4]; 4],
        vec![0, 1, 2, 0, 2, 3],
    )
}
fn mesh(
    p: Vec<[f32; 3]>,
    n: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    rgba: Vec<[f32; 4]>,
    idx: Vec<u32>,
) -> Mesh {
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, rgba);
    m.insert_indices(Indices::U32(idx));
    m
}
fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let x = ((v - a) / (b - a)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}
pub(super) fn geometry(s: &[Spark], f: &HeatPresentation) -> (Mesh, usize) {
    let mut p = Vec::with_capacity(s.len() * 4);
    let mut n = Vec::with_capacity(s.len() * 4);
    let mut uv = Vec::with_capacity(s.len() * 4);
    let mut rgba = Vec::with_capacity(s.len() * 4);
    let mut idx = Vec::with_capacity(s.len() * 6);
    for &q in s {
        let head = q.at(q.age);
        let d = head.distance(f.camera_absolute) as f32;
        if !(0.12..14.).contains(&d) {
            continue;
        }
        // Actual curved history: short exposed trail growing at start, never behind impact.
        let tail = q.at((q.age - (0.011 + 0.019 * q.phase)).max(0.));
        let dir = (head - tail).as_vec3().try_normalize();
        let Some(dir) = dir else { continue };
        let cam = (f.camera_absolute - head).as_vec3().normalize_or_zero();
        let side = dir
            .cross(cam)
            .try_normalize()
            .unwrap_or(f.camera_right_world.normalize_or(Vec3::X));
        // Taper and extinguish visibly before the supplied solid planes.
        let edge = side * q.width;
        let corners = [
            tail - edge.as_dvec3(),
            tail + edge.as_dvec3(),
            head + edge.as_dvec3(),
            head - edge.as_dvec3(),
        ];
        let clearance = corners
            .iter()
            .map(|&v| q.clearance(v))
            .fold(f64::INFINITY, f64::min) as f32;
        if clearance <= 0. {
            continue;
        }
        let t = q.age / q.life;
        let a = smooth(0., 0.025, q.age)
            * (1. - smooth(0.57, 1., t))
            * smooth(0., 0.018, clearance)
            * smooth(0.12, 0.35, d)
            * (1. - smooth(10., 14., d));
        if a < 0.005 {
            continue;
        }
        let power = (1. - t).max(0.);
        // HDR warmth cools from pale-gold through orange/copper; the shader
        // draws a narrow hot core and tapered, transparent tail, not squares.
        let col = [
            1.8 + 4.0 * power,
            0.16 + 2.60 * power * power,
            0.01 + 1.15 * power * power * power,
            a,
        ];
        let k = p.len() as u32;
        p.extend(corners.map(|v| (v - f.render_origin).as_vec3().to_array()));
        n.extend([cam.to_array(); 4]);
        uv.extend([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]);
        rgba.extend([col; 4]);
        // double-sided camera-facing triangle pair: material specializes culling
        // by orienting the winding toward the view, not duplicating draw geometry.
        if (side.cross(dir)).dot(cam) > 0. {
            idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
        } else {
            idx.extend([k, k + 2, k + 1, k, k + 3, k + 2]);
        }
    }
    let count = p.len() / 4;
    (mesh(p, n, uv, rgba, idx), count)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flight_begins_at_contact_and_does_not_cross_plane_when_live() {
        let a = ContactPlane {
            point: DVec3::new(10000000., 300., -3.),
            normal: Vec3::Y,
        };
        let e = ConfirmedContact {
            serial: 51,
            surface: super::super::ContactMaterial::Metal,
            spark_owner: super::super::SparkOwner::StudioHeat,
            plane: a,
            ejection: Vec3::X,
            radial_up: Vec3::Y,
            floor: Some(a),
        };
        let b = Burst::new(
            HeatOwner {
                source: 2,
                device: 4,
            },
            e,
            1.,
        )
        .unwrap();
        for i in 0..5 {
            let mut s = b.spark(i);
            assert!(s.origin.distance(a.point) < 0.009);
            for age in 0..70 {
                s.age = age as f32 / 100.;
                if s.alive() {
                    assert!(a.clearance(s.at(s.age)) > 0.);
                }
            }
        }
    }
}
