//! E227: immutable alpha + actual model-space height data derived from the
//! existing local original E92/E107 GLBs. See tools/nature/ice_silhouettes.py.
//! No independent candidate, object, world or runtime texture generation.
use super::super::biomes::NatureModel;

pub(crate) const SIDE: usize = 48;
pub(crate) const BANDS: usize = 6;
pub(crate) const COUNT: usize = 23;
pub(crate) const WORDS: usize = COUNT * BANDS * SIDE * SIDE / 2;
const BYTES: &[u8; WORDS * 4] = include_bytes!("nature_masks.bin");
// Atlas slot order matches the source bake, not discovery or biome index.
const SPECS: [(&str, f64, f64, u32); COUNT] = [
    ("basalt_cluster", 1.1015, 0.8008, 288),
    ("basalt_spire", 2.1513, 0.7943, 264),
    ("birch_a", 4.2024, 1.4302, 3562),
    ("birch_b", 5.5082, 2.1417, 4520),
    ("bush_a", 0.6147, 0.5760, 400),
    ("bush_flowering", 0.6817, 0.5917, 478),
    ("coastal_reed", 0.4902, 0.1881, 36),
    ("dry_tuft", 0.3268, 0.1254, 30),
    ("fungus_canopy", 3.1752, 2.0282, 1040),
    ("fungus_cluster", 0.9072, 0.5675, 2600),
    ("fungus_spire", 3.8304, 1.5962, 1040),
    ("grass_a", 0.5057, 0.4808, 516),
    ("grass_sparse", 0.3886, 0.2786, 58),
    ("moss_patch_a", 0.0661, 0.3699, 928),
    ("pine_a", 4.5051, 1.8001, 2128),
    ("pine_b", 6.9129, 1.9737, 2716),
    ("pine_sapling", 2.3486, 0.9262, 1998),
    ("pine_sparse", 4.3008, 1.7275, 838),
    ("plant_flowering", 0.5704, 0.6593, 420),
    ("stone_a", 0.9771, 0.6010, 228),
    ("stone_b", 1.0034, 0.7900, 202),
    ("stone_cluster", 1.5929, 0.9675, 632),
    ("stone_tall", 1.9434, 0.5676, 456),
];
/// Exact selected source key and authored dimensions, not a kind approximation.
/// Cozy GLBs record the exact original mask-proxy triangle count explicitly.
/// The baked legacy discovery atlas is frozen; visual LODs do not change it.
pub(crate) fn model_slot(model: &NatureModel) -> Option<u8> {
    let i = SPECS
        .binary_search_by_key(&model.key.as_str(), |v| v.0)
        .ok()?;
    let (key, height, radius, triangles) = SPECS[i];
    (model
        .path
        .strip_prefix("nature/models/")
        .and_then(|p| p.strip_suffix(".glb"))
        == Some(key)
        && model.height_m.to_bits() == height.to_bits()
        && model.footprint_radius_m.to_bits() == radius.to_bits()
        && model.legacy_mask_triangles.unwrap_or(model.triangles) == triangles)
        .then_some(i as u8)
}
/// Use spare upper bits of the existing exact f32 kind word. Kind remains
/// unchanged in the low three bits; zero upper bits denote no real source.
pub(crate) fn packed_kind(kind: usize, slot: Option<u8>) -> f32 {
    let source = slot
        .filter(|s| usize::from(*s) < COUNT)
        .map_or(0, |s| u32::from(s) + 1);
    (kind as u32 | (source << 3)) as f32
}
/// Append once after the seven unchanged original E200 discovery alpha masks.
/// Every two-byte texel stores alpha in low byte, occupied height in high byte.
pub(crate) fn append_words(words: &mut Vec<u32>) {
    words.extend(
        BYTES
            .chunks_exact(4)
            .map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]])),
    );
}
#[cfg(test)]
mod tests {
    use super::super::super::biomes::NatureManifest;
    use super::*;
    #[test]
    fn e227_actual_nature_alpha_height_atlas_all_selected_model_keys_and_bounds() {
        let manifest =
            NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
        assert_eq!(
            manifest
                .models()
                .filter(|m| model_slot(m).is_some())
                .count(),
            COUNT
        );
        let mut words = vec![0x1234_5678];
        append_words(&mut words);
        assert_eq!(words.len(), 1 + WORDS);
        assert_eq!(words[0], 0x1234_5678);
        for model in manifest.models() {
            let Some(slot) = model_slot(model) else {
                assert!(model.legacy_mask_triangles.is_none());
                continue;
            };
            let base = usize::from(slot) * BANDS * SIDE * SIDE;
            let mut covered = 0;
            for i in 0..BANDS * SIDE * SIDE {
                let index = base + i;
                let word = words[1 + index / 2] >> ((index % 2) * 16);
                let a = word & 255;
                let y = (word >> 8) & 255;
                assert_eq!(a == 0, y == 0);
                if a > 0 {
                    covered += 1;
                    let band = i / (SIDE * SIDE);
                    assert!(
                        y as usize >= band * 255 / BANDS
                            && y as usize <= ((band + 1) * 255).div_ceil(BANDS)
                    );
                }
            }
            assert!(covered > 0);
            let mut wrong = model.clone();
            wrong.legacy_mask_triangles =
                Some(model.legacy_mask_triangles.unwrap_or(model.triangles) + 1);
            assert!(model_slot(&wrong).is_none());
        }
        let tree = manifest.by_key("birch_a").unwrap();
        let rock = manifest.by_key("stone_cluster").unwrap();
        assert_eq!(model_slot(tree), Some(2));
        assert_eq!(model_slot(rock), Some(21));
        assert_eq!(packed_kind(3, model_slot(tree)), 27.);
        assert_eq!(packed_kind(2, model_slot(rock)), 178.);
        assert_eq!(packed_kind(3, None), 3.);
    }
}
