//! Small, bounded mip chain for the actual glTF trim textures only. Core glTF
//! stays portable (regular PNGs); Bevy's PNG importer supplies only mip zero.
//! The last retained level still owns a full texel of guard on each strip edge.
use bevy::{asset::AssetEvent, prelude::*, render::render_resource::TextureFormat};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Usage {
    Color,
    Normal,
    Orm,
}
fn usage(path: &Path) -> Option<Usage> {
    if !path.starts_with("materials/trims") {
        return None;
    }
    match path.file_name()?.to_str()? {
        "base_color.png" | "emissive.png" => Some(Usage::Color),
        "normal.png" => Some(Usage::Normal),
        "orm.png" => Some(Usage::Orm),
        _ => None,
    }
}
fn srgb_to_lin(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn lin_to_srgb(x: f32) -> f32 {
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    }
}
fn pixel(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}
fn filter(p: [[u8; 4]; 4], kind: Usage, linear: &[f32; 256]) -> [u8; 4] {
    let a: u32 = p.iter().map(|s| s[3] as u32).sum();
    let mut out = [0, 0, 0, ((a + 2) / 4) as u8];
    match kind {
        Usage::Color => {
            if a > 0 {
                for c in 0..3 {
                    let v = p
                        .iter()
                        .map(|s| linear[s[c] as usize] * (s[3] as f32))
                        .sum::<f32>()
                        / (a as f32);
                    out[c] = pixel(lin_to_srgb(v));
                }
            }
        }
        Usage::Normal => {
            let v = p.iter().fold(Vec3::ZERO, |acc, s| {
                acc + Vec3::new(
                    s[0] as f32 * 2. - 255.,
                    s[1] as f32 * 2. - 255.,
                    s[2] as f32 * 2. - 255.,
                )
            });
            let n = v.try_normalize().unwrap_or(Vec3::Z) * 0.5 + Vec3::splat(0.5);
            [out[0], out[1], out[2]] = [pixel(n.x), pixel(n.y), pixel(n.z)];
        }
        Usage::Orm => {
            for c in 0..3 {
                out[c] = ((p.iter().map(|s| s[c] as u32).sum::<u32>() + 2) / 4) as u8;
            }
        }
    }
    out
}
fn add_levels(data: &mut Vec<u8>, kind: Usage) {
    let linear = std::array::from_fn(|i| srgb_to_lin(i as f32 / 255.));
    let mut w = 512usize;
    let mut start = 0usize;
    data.reserve((256 * 256 + 128 * 128 + 64 * 64 + 32 * 32) * 4);
    while w > 32 {
        let next_start = data.len();
        for y in (0..w).step_by(2) {
            for x in (0..w).step_by(2) {
                let at = start + (y * w + x) * 4;
                let block = [at, at + 4, at + w * 4, at + w * 4 + 4]
                    .map(|i| data[i..i + 4].try_into().unwrap());
                data.extend_from_slice(&filter(block, kind, &linear));
            }
        }
        start = next_start;
        w /= 2;
    }
}
pub(super) fn prepare(
    mut changed: MessageReader<AssetEvent<Image>>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    for ev in changed.read() {
        let id = match *ev {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => id,
            _ => continue,
        };
        let Some(path) = server.get_path(id) else {
            continue;
        };
        let Some(kind) = usage(path.path()) else {
            continue;
        };
        let Some(mut img) = images.get_mut(id) else {
            continue;
        };
        let desc = &img.texture_descriptor;
        if desc.mip_level_count != 1
            || desc.size.width != 512
            || desc.size.height != 512
            || desc.size.depth_or_array_layers != 1
        {
            continue;
        }
        let expected = if kind == Usage::Color {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        };
        if desc.format != expected {
            warn!(
                "Trim {path}: expected {expected:?}; not filtering {:?}",
                desc.format
            );
            continue;
        }
        if img.data.as_ref().is_none_or(|d| d.len() != 512 * 512 * 4) {
            continue;
        }
        add_levels(img.data.as_mut().unwrap(), kind);
        img.texture_descriptor.mip_level_count = 5;
        info!("Trim {path}: 5 mip levels (512..32), {:?}", kind);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn material_filters_are_not_interchangeable() {
        let lut = std::array::from_fn(|i| srgb_to_lin(i as f32 / 255.));
        let b = [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        ];
        assert_eq!(filter(b, Usage::Color, &lut), [188, 188, 188, 255]);
        assert_eq!(filter(b, Usage::Orm, &lut), [128, 128, 128, 255]);
        let n = filter(
            [
                [255, 128, 128, 255],
                [0, 128, 128, 255],
                [127, 127, 255, 255],
                [128, 127, 255, 255],
            ],
            Usage::Normal,
            &lut,
        );
        assert!(n[2] >= 254 && (126..=129).contains(&n[0]));
        let p = filter(
            [
                [255, 40, 0, 255],
                [0, 0, 255, 0],
                [0, 0, 255, 0],
                [0, 0, 255, 0],
            ],
            Usage::Color,
            &lut,
        );
        assert_eq!(p, [255, 40, 0, 64]);
    }
    #[test]
    fn isolated_rows_to_last_mip() {
        let mut d = Vec::new();
        for y in 0..512 {
            for _ in 0..512 {
                d.extend_from_slice(&[(y / 128 * 63) as u8, 17, 60, 255]);
            }
        }
        add_levels(&mut d, Usage::Orm);
        assert_eq!(d.len(), 1_396_736);
        let last = &d[d.len() - 32 * 32 * 4..];
        for y in 0..32 {
            assert_eq!(last[y * 32 * 4], (y / 8 * 63) as u8);
        }
        assert_eq!(
            usage(Path::new("materials/trims/home/decals/orm.png")),
            Some(Usage::Orm)
        );
        assert_eq!(usage(Path::new("ui/orm.png")), None);
    }
}
