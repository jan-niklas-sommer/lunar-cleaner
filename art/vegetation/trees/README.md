# Cozy tree candidates (E226 vegetation review)

Original model candidates for visual approval; this directory does not change the production nature registry, spawn rules, collisions, or any existing E92 assets. `birch_a` and `birch_b` retain the existing model IDs as **candidate replacement mappings**. The others are proposed new assets, not registered IDs. All geometry is project-original, generated from reproducible procedural botanical forms; existing E92 references (`docs/review/e92/sun-overview.png`, `shade-overview.png` and the existing birch GLB dimensions) guided palette, scale and stylization only.

## Candidates

| ID | Height m | Footprint radius m | LOD0 / LOD1 / LOD2 triangles |
| --- | ---: | ---: | ---: |
| birch_a | 4.20 | 1.43 | 5612 / 2406 / 1446 |
| birch_b | 5.51 | 2.14 | 8848 / 3738 / 2266 |
| frost_willow_a | 1.22 | 1.05 | 5730 / 2484 / 1432 |
| frost_willow_b | 1.76 | 1.28 | 7424 / 3194 / 1842 |
| frost_willow_c | 2.42 | 1.57 | 9118 / 3904 / 2252 |
| broadleaf_canopy | 5.25 | 3.10 | 10356 / 4350 / 2662 |
| dead_tree | 3.95 | 1.65 | 1080 / 690 / 442 |
| mountain_birch | 1.88 | 1.42 | 7524 / 3306 / 2030 |

Every model has `*_lod0.glb`, `*_lod1.glb`, `*_lod2.glb`, metre units, +Y up, +X right, -Z forward and a named `Ground` node at the identity origin. Birch variants match original height and maximum radial footprint (4.2024 m/1.4302 m and 5.5082 m/2.1417 m). All three LODs preserve exact height and radial footprint. Crowns use curved tapered trunk limbs, asymmetrical lobe groups, secondary/smaller boughs and folded leaves with individual subtle warm accents. Willows differ structurally, rather than only by scale; a broad lower canopy and snapped, leafless dead tree expand the silhouettes. The mountain birch is an original wind-pruned, multi-stem addition with curved pale bark, a root-collar fork, sparse weather-pruned spur and an asymmetric, compact birch canopy. Leaf and bark patches use integral colored geometry rather than coplanar surface decals. Biological connections intentionally interpenetrate at branch sockets and petiole joints, not detached decorative balls.

## Review evidence

`review/review.png` is the original seven-model LOD0 overview at three angles; the subsequently added mountain birch has its own complete individual review. `review/<id>/review.png` shows all three LODs (rows) photographed at three angles (columns). Their accompanying `metrics.json` files record the CPU preview metrics. The preview is software depth-buffer rendering, not an actual Bevy frame; no GPU or game-state claim is made. Local visual iteration focused on separating trunk/foliage lobes, softening excessive spikes, reducing dense near-LOD geometry, preserving silhouette coverage in far LOD, correcting root-plane clipping and duplicate internal twig caps. The final overview showed no obvious exposed floaters or exterior clipping at the inspected angles. Internal branch/leaf intersections are intentional; an exhaustive solid intersection proof was not performed.

## Rebuild and validation

From the repository root, no third-party package is needed to regenerate or independently parse the GLBs:

```sh
python3 art/vegetation/trees/build.py
python3 art/vegetation/trees/validate.py
```

`manifest.json` describes each model/LOD's candidate mapping, material names, exact extents, triangle count, SHA-256 and attachment counts. `validation.json` is the recorded independent parser check: all 24 files/8 models passed (94,136 triangles in total), including header/accessors, finite geometry, normals, winding, duplicate/degenerate faces, Ground transform, ground tolerance, bounds, hashes and progressive triangle reduction. A second deterministic generation produced byte-identical hashes across all 24 GLBs and the manifest. The additional mountain birch did not change the original 21 GLB bytes. Actual Bevy import, terrain-contact checks on real slopes, scene-light/material assessment, and runtime LOD transition/performance checks remain for core integration after visual approval. No existing game assets or runtime were modified. No upstream dependency or external model was added.
