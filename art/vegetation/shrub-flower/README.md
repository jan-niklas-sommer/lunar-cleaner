# Cozy shrubs, ferns and wildflowers — E226 candidate package

Six original low-poly vegetation forms, three authored geometric LODs each. This is a review package; no production IDs, registry, placement or game materials have been changed. The previous `assets/nature/manifest.toml` scale and E92 sunlight/shade captures guided dimensions and the restrained sage-green palette. Shapes and materials are generated from scratch, without importing or modifying reference meshes.

| Candidate | Existing replacement | Top Y / footprint radius (m) | LOD0 / LOD1 / LOD2 triangles |
|---|---|---|---|
| `bush_a` | bush_a | .6147 / .576 | 3266 / 2526 / 1272 |
| `bush_flowering` | bush_flowering | .6817 / .5917 | 4988 / 3758 / 2084 |
| `plant_flowering` | plant_flowering | .5704 / .6593 | 1498 / 974 / 572 |
| `fern` | new, pending registry decision | .62 / .68 | 4348 / 2500 / 1168 |
| `alpine_flower_carpet` | new, pending registry decision | .235 / .62 | 3010 / 2254 / 1260 |
| `berry_bush` | new, pending registry decision | .53 / .49 | 4650 / 3166 / 1944 |

All models are in meters, +Y up, with an identity `Ground` node and stems planted slightly below Y=0 for terrain contact. Existing top heights and radial footprints are preserved in all LODs; the rooted volume extends below the ground anchor. New alpine flower carpet intentionally comprises seven closely spaced, separately rooted little flowers. Leaves are small closed lenticular meshes with modeled ridges; flowers have petal geometry, calyx, and pollen. Lower LODs remove finer leaf/pinna details, not the main growth axes. The berry shrub has its own narrower leaves and eight clusters of 2–3 hanging amber/coral/russet fruits, individually attached via pedicels. All materials are original opaque, matte colors with small warm accents among cool greens, no image textures or external art dependencies.

## Rebuild and validation

From this directory (Python 3.9 or newer, standard library only):

```sh
python3 build.py
PYTHONDONTWRITEBYTECODE=1 python3 validate.py
```

`manifest.json` maps filenames, SHA-256, bounds, materials, component data, and triangle counts. `validation.json` records independent GLB structure and triangle checks, finite positions/UVs/normals, duplicate/degenerate face checks, authored component manifold topology, orientation, and 2,367 growth junction supports across all LODs. Components intentionally overlap at their growth junctions: these are separate closed meshes, not a boolean-unioned watertight plant. The junction checks confirm attachment, not exhaustive pairwise intersection or absence of all possible occlusions.

`review/review.png` shows the original five LOD0 candidates from three CPU-rendered viewpoints; the berry bush has its own new sheet. Each `review/<candidate>/review.png` compares all three LODs from the same three viewpoints. These CPU previews do not emulate Bevy shaders, snow deposition, or actual game lighting; below-ground root stubs may remain visible in their simplified background. Visual inspection confirms distinct silhouettes and progressive simplification without a large footprint shift. Actual engine rendering, placement, snow transitions, scaling under scene load, and Lasse/Jan's explicit per-model approval are pending. Keep the existing runtime assets unchanged until acceptance and integration.
