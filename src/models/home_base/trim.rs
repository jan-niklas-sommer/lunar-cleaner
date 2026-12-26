//! E153: projected station face charts and two guarded trim atlas groups.
//! All polygons remain the real surface. Broad tiles are partitioned within
//! their original plane; no coplanar decal overlay, no duplicate depth layer.
use super::{Art, Batch, Geometry};
use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};

const DENSITY: f32 = 320.;
const WIDTH: f32 = 512. / DENSITY;
const STRIP: f32 = 95. / DENSITY;
const ROOT: &str = "materials/trims/station";

fn load(server: &AssetServer, path: String, srgb: bool, repeat: bool) -> Handle<Image> {
    server
        .load_builder()
        .with_settings(move |s: &mut ImageLoaderSettings| {
            s.is_srgb = srgb;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: if repeat {
                    ImageAddressMode::Repeat
                } else {
                    ImageAddressMode::ClampToEdge
                },
                address_mode_v: ImageAddressMode::ClampToEdge,
                lod_max_clamp: 4.,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(path)
}
pub(super) fn material(server: &AssetServer, kind: Art) -> StandardMaterial {
    let decal = kind == Art::PaintedDecal;
    let folder = if decal {
        format!("{ROOT}/decals")
    } else {
        ROOT.to_owned()
    };
    let orm = load(server, format!("{folder}/orm.png"), false, !decal);
    StandardMaterial {
        base_color: match kind {
            Art::TrimWalkway => Color::srgb(0.72, 0.84, 0.91),
            Art::TrimParking => Color::srgb(0.88, 0.94, 0.90),
            _ => Color::WHITE,
        },
        base_color_texture: Some(load(
            server,
            format!("{folder}/base_color.png"),
            true,
            !decal,
        )),
        normal_map_texture: Some(load(server, format!("{folder}/normal.png"), false, !decal)),
        occlusion_texture: Some(orm.clone()),
        metallic_roughness_texture: Some(orm),
        metallic: 1.,
        perceptual_roughness: 1.,
        ..default()
    }
}
pub(super) fn normal(p: &[Vec3]) -> Option<Vec3> {
    if p.len() < 3 {
        return None;
    }
    for i in 1..p.len() - 1 {
        if let Some(n) = (p[i] - p[0]).cross(p[i + 1] - p[0]).try_normalize() {
            return Some(n);
        }
    }
    None
}
fn bounds(p: &[Vec3], a: Vec3) -> (f32, f32) {
    p.iter()
        .map(|q| q.dot(a))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
}
fn strip_plane(p: &[Vec3], axis: Vec3, edge: f32, keep_more: bool) -> Vec<Vec3> {
    let mut out = Vec::new();
    if p.len() < 3 {
        return out;
    }
    let within = |q: Vec3| {
        if keep_more {
            q.dot(axis) >= edge
        } else {
            q.dot(axis) <= edge
        }
    };
    for i in 0..p.len() {
        let a = p[i];
        let b = p[(i + 1) % p.len()];
        let in_a = within(a);
        let in_b = within(b);
        if in_a {
            out.push(a);
        }
        if in_a != in_b {
            let d = b.dot(axis) - a.dot(axis);
            if d.abs() > 1e-7 {
                let t = ((edge - a.dot(axis)) / d).clamp(0., 1.);
                out.push(a.lerp(b, t));
            }
        }
    }
    clean(out)
}
fn clean(mut p: Vec<Vec3>) -> Vec<Vec3> {
    p.dedup_by(|a, b| a.distance_squared(*b) < 1e-10);
    if p.len() > 2 && p[0].distance_squared(*p.last().unwrap()) < 1e-10 {
        p.pop();
    }
    let mut i = 0;
    while i < p.len() && p.len() > 2 {
        let j = (i + p.len() - 1) % p.len();
        let k = (i + 1) % p.len();
        let a = p[i] - p[j];
        let b = p[k] - p[i];
        if a.cross(b).length_squared() < 1e-14 {
            p.remove(i);
        } else {
            i += 1;
        }
    }
    p
}
fn basis(p: &[Vec3], n: Vec3) -> (Vec3, Vec3, f32, f32) {
    let axis = [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .filter_map(|a| (a - n * n.dot(a)).try_normalize())
        .max_by(|a, b| {
            let (lo, hi) = bounds(p, *a);
            let (l, h) = bounds(p, *b);
            (hi - lo).total_cmp(&(h - l))
        })
        .unwrap_or(Vec3::X);
    let down = n.cross(axis).normalize_or_zero();
    let (a, b) = bounds(p, axis);
    let (c, d) = bounds(p, down);
    (axis, down, b - a, d - c)
}
fn partition(batch: &mut Batch, p: &[Vec3], n: Vec3, u: Vec3, v: Vec3, row: usize) {
    let (lo, hi) = bounds(p, v);
    let width = hi - lo;
    if width < 1e-6 {
        return;
    }
    let count = (width / STRIP).ceil().max(1.) as usize;
    for i in 0..count {
        let a = lo + width * i as f32 / count as f32;
        let b = lo + width * (i + 1) as f32 / count as f32;
        let mut poly = strip_plane(p, v, a, true);
        poly = strip_plane(&poly, v, b, false);
        if poly.len() < 3 || normal(&poly).is_none() {
            continue;
        }
        let mid = (a + b) * 0.5;
        let uv: Vec<_> = poly
            .iter()
            .map(|q| {
                [
                    (q.dot(u) / WIDTH),
                    (128. * row as f32 + 64. + DENSITY * (q.dot(v) - mid))
                        .clamp(128. * row as f32 + 16.5, 128. * row as f32 + 111.5)
                        / 512.,
                ]
            })
            .collect();
        batch.append(&poly, n, &uv, [u.x, u.y, u.z, 1.]);
    }
}
/// Use trims only for the existing manufactured surface appropriate to their
/// cross-section. The broad, calm roof skin and all bevels stay solid material.
pub(super) fn face(g: &mut Geometry, kind: Art, p: &[Vec3]) -> bool {
    let Some(n) = normal(p) else {
        return false;
    };
    let (u, v, long, short) = basis(p, n);
    let row = match kind {
        Art::Deck | Art::Walkway | Art::Parking if n.y > 0.90 => 0,
        Art::Galvanized if n.y > 0.85 && long > 0.3 && short > 0.12 => 0,
        Art::Steel | Art::Flange if long > 0.55 && short > 0.055 && short < 0.40 => 1,
        Art::Cabinet if long > 0.32 && short > 0.14 => 2,
        Art::Utility if long > 0.25 && short > 0.038 => 3,
        _ => return false,
    };
    let dest = match kind {
        Art::Walkway => Art::TrimWalkway,
        Art::Parking => Art::TrimParking,
        _ => Art::TrimStation,
    };
    // The insulated case's long edge runs horizontally; do not rotate a
    // service latch or wall seam vertically just because the face is tall.
    let (u, v) = if row == 2 && n.y.abs() < 0.45 {
        let u = Vec3::Y.cross(n).normalize();
        (u, n.cross(u))
    } else {
        (u, v)
    };
    partition(g.0.entry(dest).or_default(), p, n, u, v, row);
    true
}
pub(super) fn printed(g: &mut Geometry, p: &[Vec3], row: usize) {
    let Some(n) = normal(p) else {
        return;
    };
    // Left-to-right when approached from the station ramp, or when looking
    // down on the work surface. Bevy's V points toward the bottom of the label.
    let u = -Vec3::X;
    let v = -n.cross(u);
    let (a, b) = bounds(p, u);
    let (c, d) = bounds(p, v);
    if b - a < 1e-5 || d - c < 1e-5 {
        return;
    }
    let uv: Vec<_> = p
        .iter()
        .map(|q| {
            [
                (0.5 + 511. * (q.dot(u) - a) / (b - a)) / 512.,
                (128. * row as f32 + 16.5 + 95. * (q.dot(v) - c) / (d - c)) / 512.,
            ]
        })
        .collect();
    g.0.entry(Art::PaintedDecal)
        .or_default()
        .append(p, n, &uv, [u.x, u.y, u.z, -1.]);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_tile_partitions_within_row_and_preserves_area() {
        let poly = [
            Vec3::new(0., 0., 0.),
            Vec3::new(0., 0., 1.),
            Vec3::new(1.7, 0., 1.),
            Vec3::new(1.7, 0., 0.),
        ];
        let mut g = Geometry::default();
        assert!(face(&mut g, Art::Deck, &poly));
        let b = &g.0[&Art::TrimStation];
        assert!(b.p.len() > poly.len());
        let area: f32 = b
            .indices
            .chunks_exact(3)
            .map(|i| {
                let a = Vec3::from_array(b.p[i[0] as usize]);
                let c = Vec3::from_array(b.p[i[1] as usize]);
                let d = Vec3::from_array(b.p[i[2] as usize]);
                (c - a).cross(d - a).length() * 0.5
            })
            .sum();
        assert!((area - 1.7).abs() < 1e-4);
        assert!(
            b.uv.iter()
                .all(|q| q[1] >= 16.5 / 512. && q[1] <= 111.5 / 512.)
        );
        assert!(b.tan.iter().all(|q| q[3] == 1.));
    }
}
