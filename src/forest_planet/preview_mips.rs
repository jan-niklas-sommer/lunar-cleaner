//! Complete filtered mip chains for the delivered Cozy PBR texture set.
//!
//! PNGs remain byte-identical in the asset package. The glTF loader assigns
//! colorspace and addressing from the authored material; this plugin adds only
//! the missing in-memory mip levels and trilinear/anisotropic filtering.
use bevy::{
    asset::{AssetEvent, AssetEventSystems},
    image::ImageFilterMode,
    prelude::*,
    render::render_resource::{TextureDimension, TextureFormat},
};
use std::path::Path;

pub struct CozyTextureMipsPlugin;
impl Plugin for CozyTextureMipsPlugin {
    fn build(&self, app: &mut App) {
        // AssetEventSystems publishes additions in PostUpdate. Finish the
        // chain in that same frame, before extraction can send mip 0 alone.
        app.add_systems(PostUpdate, prepare.after(AssetEventSystems));
        if std::env::var_os("FOREST_MATERIAL_AUDIT").is_some()
            && (std::env::var_os("FOREST_REVIEW_ROUTE").is_some()
                || std::env::var_os("FOREST_TOOL_REVIEW").is_some()
                || std::env::var_os("FOREST_GLOBAL_PROOF").is_some())
        {
            audit::install(app);
        }
    }
}

// Proof only. A scene request, a camera culling result and a resident GPU
// texture are different observations. Never pin an asset to collect them.
mod audit {
    use super::*;
    use bevy::{
        camera::visibility::VisibleEntities,
        render::{Render, RenderApp, RenderSystems, render_asset::RenderAssets, texture::GpuImage},
    };
    use std::{any::TypeId, collections::HashSet};

    pub(super) fn install(app: &mut App) {
        app.add_systems(Last, instances);
        // The normal framing crops the near cuff and bottom of the lighter.
        // Use a separate diagnostic take. Never count it as a gameplay view.
        if std::env::var_os("FOREST_TOOL_REVIEW").is_some()
            && std::env::var_os("FOREST_MATERIAL_WIDE").is_some()
        {
            app.add_systems(PostStartup, inspect_cuffs);
        }
        app.sub_app_mut(RenderApp)
            .add_systems(Render, uploaded.after(RenderSystems::PrepareAssets));
    }

    fn inspect_cuffs(mut cameras: Query<&mut Projection, With<Camera3d>>) {
        for mut projection in &mut cameras {
            if let Projection::Perspective(lens) = &mut *projection {
                lens.fov = 96_f32.to_radians();
                println!("GLB_INSPECTION tool_review vertical_fov_deg=96");
            }
        }
    }

    #[derive(Default)]
    struct Visited {
        spawned: HashSet<AssetId<Mesh>>,
        in_view: HashSet<AssetId<Mesh>>,
    }

    fn instances(
        mut visited: Local<Visited>,
        server: Res<AssetServer>,
        added: Query<&Mesh3d, Added<Mesh3d>>,
        cameras: Query<&VisibleEntities, With<Camera3d>>,
        meshes: Query<&Mesh3d>,
    ) {
        let report = |event: &str, id| {
            if let Some(path) = server.get_path(id)
                && path.path().extension().is_some_and(|ext| ext == "glb")
            {
                println!("GLB_{event} {path}");
            }
        };
        for mesh in &added {
            if visited.spawned.insert(mesh.id()) {
                report("MESH", mesh.id());
            }
        }
        // A camera's candidate list excludes shadow-only visibility. It does
        // not promise a visible pixel behind opaque foreground geometry.
        for camera in &cameras {
            for &entity in camera.iter(TypeId::of::<Mesh3d>()) {
                if let Ok(mesh) = meshes.get(entity)
                    && visited.in_view.insert(mesh.id())
                {
                    report("CANDIDATE", mesh.id());
                }
            }
        }
    }

    fn uploaded(
        textures: Res<RenderAssets<GpuImage>>,
        server: Res<AssetServer>,
        mut seen: Local<HashSet<(AssetId<Image>, u32)>>,
    ) {
        for (id, gpu) in textures.iter() {
            let levels = gpu.texture.mip_level_count();
            if !gpu.had_data || !seen.insert((id, levels)) {
                continue;
            }
            let size = gpu.texture.size();
            let layers = size.depth_or_array_layers;
            let path = server.get_path(id);
            if path.is_none() && (size.width, size.height, layers) == (128, 64, 180) {
                println!(
                    "GPU_AUX tool_frames {:?} 128 64 180 {levels}",
                    gpu.texture.format()
                );
                continue;
            }
            // Separate from the PBR inventory: a generated data texture and
            // the HUD art are not model materials.
            if path
                .as_ref()
                .is_some_and(|p| p.path() == Path::new("studio/cozy/hud/reticle.png"))
                || (path.is_none() && gpu.texture.format() == TextureFormat::R8Unorm)
            {
                let label = if path.is_some() {
                    "reticle"
                } else {
                    "anonymous_r8"
                };
                println!(
                    "GPU_AUX {label} {:?} {} {} {layers} {levels}",
                    gpu.texture.format(),
                    size.width,
                    size.height
                );
                continue;
            }
            let asset = match path {
                Some(ref p) if p.path().starts_with("forest") || usage(p.path()).is_some() => {
                    p.to_string()
                }
                None if (size.width, size.height, layers, levels) == (512, 512, 10, 10) => {
                    "brushes".to_string()
                }
                None if (size.width, size.height, layers, levels) == (2048, 2048, 1, 12) => {
                    "macro".to_string()
                }
                None if gpu.texture_descriptor.label == Some("E257_habitat") => {
                    "habitat".to_string()
                }
                _ => continue,
            };
            println!(
                "GPU_TEXTURE {asset} {:?} {} {} {layers} {levels}",
                gpu.texture.format(),
                size.width,
                size.height
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Usage {
    Color,
    Normal,
    Orm,
}

fn usage(path: &Path) -> Option<Usage> {
    let parent = path.parent()?;
    let name = path.file_name()?.to_str()?;
    // Keep the original Cozy delivery contract unchanged.
    if parent == Path::new("forest/claude/texturen") {
        return if name.ends_with("_basecolor.png") || name.ends_with("_emissive.png") {
            Some(Usage::Color)
        } else if name.ends_with("_normal.png") {
            Some(Usage::Normal)
        } else if name.ends_with("_orm.png") {
            Some(Usage::Orm)
        } else {
            None
        };
    }
    // E259: exact external Runtime aliases from the verified HD tree bank.
    // No directory-wide suffix matching: unrelated/generated maps keep their
    // own loader contract. Image format/size/level checks still apply below.
    if parent == Path::new("forest/texturen") {
        return match name {
            "hirnholz_basecolor.png" | "moos_basecolor.png" | "rinde_birke_basecolor.png"
            | "rinde_eiche_basecolor.png" | "rinde_kiefer_basecolor.png" => Some(Usage::Color),
            "hirnholz_normal.png" | "moos_normal.png" | "rinde_birke_normal.png"
            | "rinde_eiche_normal.png" | "rinde_kiefer_normal.png" => Some(Usage::Normal),
            "hirnholz_orm.png" | "moos_orm.png" | "rinde_birke_orm.png"
            | "rinde_eiche_orm.png" | "rinde_kiefer_orm.png" => Some(Usage::Orm),
            _ => None,
        };
    }
    if parent == Path::new("models/player/texturen") {
        return match name {
            "gewebe_basecolor.png" | "leder_basecolor.png" | "metall_basecolor.png"
            | "stoff_basecolor.png" => Some(Usage::Color),
            "gewebe_normal.png" | "leder_normal.png" | "metall_normal.png" | "stoff_normal.png" => {
                Some(Usage::Normal)
            }
            "gewebe_orm.png" | "leder_orm.png" | "metall_orm.png" | "stoff_orm.png" => Some(Usage::Orm),
            _ => None,
        };
    }
    if parent == Path::new("materials/trims/common") || parent == Path::new("materials/trims/tech") {
        return match name {
            "base_color.png" => Some(Usage::Color),
            "normal.png" => Some(Usage::Normal),
            "orm.png" => Some(Usage::Orm),
            // Actual E151 optical strip/ring GLBs bind this PNG exclusively
            // as emissiveTexture (sRGB), not as a linear data texture.
            "emissive.png" if parent == Path::new("materials/trims/tech") => Some(Usage::Color),
            _ => None,
        };
    }
    None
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
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    }
}

fn pixel(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}

fn filter(p: [[u8; 4]; 4], kind: Usage, linear: &[f32; 256]) -> [u8; 4] {
    let alpha: u32 = p.iter().map(|s| s[3] as u32).sum();
    let mut out = [0, 0, 0, ((alpha + 2) / 4) as u8];
    match kind {
        Usage::Color => {
            for c in 0..3 {
                // Keep unassociated RGB under transparent pixels. In a partially
                // covered block, only visible samples contribute to the color.
                let v = if alpha == 0 {
                    p.iter().map(|s| linear[s[c] as usize]).sum::<f32>() * 0.25
                } else {
                    p.iter()
                        .map(|s| linear[s[c] as usize] * s[3] as f32)
                        .sum::<f32>()
                        / alpha as f32
                };
                out[c] = pixel(lin_to_srgb(v));
            }
        }
        Usage::Normal => {
            let sum = p.iter().fold(Vec3::ZERO, |acc, s| {
                acc + Vec3::new(
                    s[0] as f32 * 2. - 255.,
                    s[1] as f32 * 2. - 255.,
                    s[2] as f32 * 2. - 255.,
                )
            });
            let n = sum.try_normalize().unwrap_or(Vec3::Z) * 0.5 + Vec3::splat(0.5);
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

/// The Bevy/DDS image data layout is sequential mip-major for one 2D layer.
/// Keep mip zero untouched and append every square level down to 1x1.
fn add_levels(data: &mut Vec<u8>, size: usize, kind: Usage) -> u32 {
    debug_assert!(size.is_power_of_two() && data.len() == size * size * 4);
    let linear = std::array::from_fn(|i| srgb_to_lin(i as f32 / 255.));
    let mut w = size;
    let mut start = 0usize;
    let mut levels = 1u32;
    // Bound fully by the geometric series: < 1/3 of the original pixel data.
    data.reserve(size * size * 4 / 3);
    while w > 1 {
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
        levels += 1;
    }
    levels
}

fn eligible(image: &Image, kind: Usage) -> bool {
    let desc = &image.texture_descriptor;
    let size = desc.size.width;
    let expected = match kind {
        Usage::Color => TextureFormat::Rgba8UnormSrgb,
        Usage::Normal | Usage::Orm => TextureFormat::Rgba8Unorm,
    };
    desc.dimension == TextureDimension::D2
        && desc.mip_level_count == 1
        && desc.size.height == size
        && desc.size.depth_or_array_layers == 1
        && matches!(size, 512 | 1024)
        && desc.format == expected
        && image
            .data
            .as_ref()
            .is_some_and(|d| d.len() == size as usize * size as usize * 4)
}

fn prepare(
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
        // This asset is already marked for extraction by the original event.
        // Queuing Modified here would re-upload every texture next frame.
        let Some(img) = images.get_mut_untracked(id) else {
            continue;
        };
        if !eligible(img, kind) {
            continue;
        }
        let size = img.texture_descriptor.size.width as usize;
        let levels = add_levels(img.data.as_mut().unwrap(), size, kind);
        img.texture_descriptor.mip_level_count = levels;
        // The glTF loader has already created a descriptor using the original
        // wrap/clamp modes. Mutate filters only; never replace the descriptor.
        let sampler = img.sampler.get_or_init_descriptor();
        sampler.set_filter(ImageFilterMode::Linear);
        sampler.lod_max_clamp = (levels - 1) as f32;
        // All three filters are now linear, satisfying the sampler constraint.
        // 4x keeps the cost bounded even for the dense landscape.
        if sampler.compare.is_none() {
            sampler.anisotropy_clamp = 4;
        }
        if std::env::var_os("FOREST_REVIEW_ROUTE").is_some()
            || std::env::var_os("FOREST_GLOBAL_PROOF").is_some()
        {
            println!("PREPARED {path} {levels} {size} {kind:?}");
        }
        info!("COZY_TEXTURE_MIPS {path}: {levels} levels ({size}..1), {kind:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_delivery_pbr_paths_are_selected() {
        for (name, expected) in [
            ("holz_basecolor.png", Usage::Color),
            ("fenster_emissive.png", Usage::Color),
            ("holz_normal.png", Usage::Normal),
            ("birkenlaub_orm.png", Usage::Orm),
        ] {
            assert_eq!(
                usage(&Path::new("forest/claude/texturen").join(name)),
                Some(expected)
            );
        }
        assert_eq!(usage(Path::new("materials/trims/station/normal.png")), None);
        assert_eq!(usage(Path::new("forest/claude/texturen/unknown.png")), None);
        assert_eq!(usage(Path::new("claude_fx/holz_basecolor.png")), None);
    }

    #[test]
    fn exact_current_external_aliases_and_trims_are_selected() {
        let mut count = 0;
        for (dir, stems) in [
            ("forest/texturen", &[
                "hirnholz", "moos", "rinde_birke", "rinde_eiche", "rinde_kiefer",
            ][..]),
            ("models/player/texturen", &["gewebe", "leder", "metall", "stoff"][..]),
        ] {
            for stem in stems {
                for (suffix, expected) in [
                    ("basecolor", Usage::Color), ("normal", Usage::Normal), ("orm", Usage::Orm),
                ] {
                    assert_eq!(usage(&Path::new(dir).join(format!("{stem}_{suffix}.png"))), Some(expected));
                    count += 1;
                }
            }
        }
        for dir in ["materials/trims/common", "materials/trims/tech"] {
            for (name, expected) in [
                ("base_color.png", Usage::Color), ("normal.png", Usage::Normal), ("orm.png", Usage::Orm),
            ] {
                assert_eq!(usage(&Path::new(dir).join(name)), Some(expected));
                count += 1;
            }
        }
        assert_eq!(usage(Path::new("materials/trims/tech/emissive.png")), Some(Usage::Color));
        count += 1;
        assert_eq!(count, 34);
        for path in [
            "forest/texturen/other_normal.png",
            "forest/texturen/rinde_kiefer_emissive.png",
            "forest/texturen/sub/moos_normal.png",
            "models/player/texturen/unknown_basecolor.png",
            "materials/trims/common/emissive.png",
            "materials/trims/tech/basecolor.png",
            "materials/trims/station/normal.png",
            "models/player/other/gewebe_orm.png",
        ] {
            assert_eq!(usage(Path::new(path)), None, "{path}");
        }
    }

    #[test]
    fn filters_work_in_correct_spaces() {
        let lut = std::array::from_fn(|i| srgb_to_lin(i as f32 / 255.));
        let block = [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        ];
        assert_eq!(filter(block, Usage::Color, &lut), [188, 188, 188, 255]);
        assert_eq!(filter(block, Usage::Orm, &lut), [128, 128, 128, 255]);
        let edge = [
            [255, 40, 0, 255],
            [0, 0, 255, 0],
            [0, 0, 255, 0],
            [0, 0, 255, 0],
        ];
        assert_eq!(filter(edge, Usage::Color, &lut), [255, 40, 0, 64]);
        let normals = [
            [255, 128, 128, 255],
            [0, 128, 128, 255],
            [127, 127, 255, 255],
            [128, 127, 255, 255],
        ];
        let n = filter(normals, Usage::Normal, &lut);
        assert!(n[2] >= 254 && (126..=129).contains(&n[0]));
    }

    #[test]
    fn mip_zero_unchanged_and_full_chain_through_single_pixel() {
        for size in [512usize, 1024] {
            let base = [50u8, 100, 150, 255].repeat(size * size);
            let mut data = base.clone();
            let levels = add_levels(&mut data, size, Usage::Orm);
            assert_eq!(levels, size.ilog2() + 1);
            assert_eq!(data.len(), (size * size * 4 - 1) / 3 * 4);
            assert_eq!(&data[..base.len()], &base);
            assert_eq!(&data[data.len() - 4..], &[50, 100, 150, 255]);
        }
    }
}
