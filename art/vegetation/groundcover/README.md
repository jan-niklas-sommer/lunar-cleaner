# Original Cozy groundcover candidates

E226 vegetation authoring package; model approval candidates only. Runtime asset registration and legacy GLBs remain unchanged. No source geometry or textures were copied. The existing E92 `assets/nature/manifest.toml` establishes legacy dimensions; the in-game `docs/review/e92/sun-overview.png` and `shade-overview.png` establish terrain scale and muted green art direction.

| Candidate | Role | LOD0 / LOD1 / LOD2 triangles |
|---|---|---:|
| `grass_a` | dense meadow replacement | 816 / 384 / 192 |
| `grass_sparse` | sparse grass replacement | 224 / 120 / 96 |
| `dry_tuft` | warm dry meadow replacement | 308 / 168 / 112 |
| `coastal_reed` | taller wet edge replacement | 444 / 216 / 128 |
| `moss_patch_a` | scalloped cushion replacement | 1440 / 496 / 192 |
| `lichen_mat_a` | rock encrustation, new | 1120 / 448 / 240 |
| `succulent_rosette_a` | drought/volcanic, new | 576 / 216 / 168 |
| `marsh_plant_low_a` | lower wetland vegetation, new | 684 / 240 / 128 |
| `alpine_cushion_a` | compact evergreen cold-biome pillow, new | 1704 / 788 / 432 |

`models/` holds all 27 original GLBs, `manifest.json` maps files and roles to measured geometry, material sets, dimensions and SHA-256. All are in metres, +Y up, with an explicit identity `Ground` node. Legacy top height, footprint radius and minimum Y match across each LOD and legacy contract exactly to six decimal places. All other candidates also retain their height, radius and root contact across LODs. Closed thickness instead of intersecting thin alpha cards; no texture dependency. Stems/seedheads join intentionally at the base, and cushion bases are socketed into a surface using the actual parent mesh. Lichen crust has low relief and grounded satellite contours. Gradual LOD simplification preserves plant silhouettes and the reed seedhead volume.

## Reproduction and review

From the repository root, using Python 3.9+ (stdlib only, existing `art/meshkit.py`):

```sh
python3 art/vegetation/groundcover/build.py
python3 art/vegetation/groundcover/validate.py
```

The independent byte-level checker verifies GLB headers, hashes, root identity, finite vertex/normal data, nondegenerate/unique triangles, material and triangle counts, consistently oriented closed welded edges, measured dimensions, ground contact and progressive LOD reductions. All 27 pass. CPU depth-buffer review images: `review/review.png` (first eight LOD0 multi-angle), `review/lod-overview.png` (first eight all LODs), and `review/<key>/review.png` (full-size detail). New `alpine_cushion_a` has a continuous rounded body with three radial tiers of broad solid leafy lobes, pale tips, drooping rim and short ivory/gold flowers; every lobe center is socketed into the sampled core surface, stable 0.205 m height and 0.28 m radius, and its own `review/alpine_cushion_a/review.png` all-LOD contact sheet. Prior 24 approved candidate GLBs retained byte-identical. Geometry issues found during CPU review were corrected: thin pointed seedheads at low LOD, moss slab shape, low relief lichen, and overly angular marsh leaves.

Approval gates still open: visual human per-model approval, actual Bevy import/PBR appearance, placement/terrain-contact and LOD switching in representative dense scenes, and game performance. CPU previews and topology checks do not prove zero mesh self-intersections or runtime acceptance; natural joins are intentionally intersecting at attachment roots rather than boolean merged. No gameplay, registry, placement, engine or studio files changed.
