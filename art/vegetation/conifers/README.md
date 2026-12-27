# E226 vegetation candidate package – conifers

Four original, reproducible sculpted conifer models for review; 12 GLBs in
total. No production model, registry, placement rule, or gameplay code has
been changed. Do not treat this package as native Bevy acceptance. Human
per-model approval and productive integration remain separate.

## Review and dimensions

Existing E92 reference models inspected under `assets/nature/models/`:
`pine_a.glb`, `pine_b.glb`, `pine_sapling.glb`, `pine_sparse.glb`;
existing `assets/nature/manifest.toml`, actual `docs/review/e92/sun-overview.png`
and `shade-overview.png` supplied context for muted sage/teal needles, bark
and shape language. Candidate shapes are independently generated, original,
without copied or downloaded geometry, textures, or alpha cards.
Review contact sheets in `review/` and each `review/pine_*/` show actual
depth-buffer rendered GLBs from three angles; individual directories include
all three LODs. `manifest.json` records precise metrics and SHA-256 hashes.

| Existing ID | Height (m) | Radius (m) | Original tris | LOD0 | LOD1 | LOD2 |
|---|---:|---:|---:|---:|---:|---:|
| pine_a (full lower crown) | 4.5051 | 1.8001 | 2128 | 9932 | 6126 | 2272 |
| pine_b (tall raised crown) | 6.9129 | 1.9737 | 2716 | 10296 | 6280 | 2316 |
| pine_sapling (young low crown) | 2.3486 | 0.9262 | 1998 | 8920 | 5664 | 2140 |
| pine_sparse (weathered open crown) | 4.3008 | 1.7275 | 838 | 5576 | 3492 | 1342 |

Ground root exactly at origin, right-handed metre axes +Y up, +X right,
-Z forward. All LODs share deterministic asymmetrical branch origins and
endpoints, consistent scale, and muted matte color palette. Each LOD has
a single geometry node and one primitive per used material (8–9 in total)
for fewer draw primitives than individual branch meshes. Larger LOD0/1
triangle budgets are a cost of closed rounded geometry vs thin alpha cards:
native forest-scale GPU profiling remains an explicit gate, along with
transition/LOD crossfade checking. Close models have layered rounded needle
clusters; distant models reduce side shoots and cross section subdivisions.

## Reproduction and checks

Run from the root of this worktree:

    python3 -B art/vegetation/conifers/build.py

Python standard library plus the repository's existing read-only meshkit.
The generator verifies finite coordinates, unit normals, duplicate and
degenerate triangles, non-negative ground height, preserved extents (5% max),
and descending LOD triangles. Geometry is baked into the GLB with exact
Ground hierarchy. Material inputs are authored in sRGB and meshkit converts
to linear factors. All source and generated outputs are CC0-1.0.

Each tree is intentionally built of overlapping closed woody lofts, needle
root volume and individually rooted curved branch bough lofts. Wood/foliage
joints and sister sprays meet inside the parent volume; no coplanar exterior
duplicates. Tested exact final scaled construction geometry with meshkit's
sampled surface proximity checker: all 12 report zero floating assemblies,
with 18 mm proximity cell size (12 mm on saplings). This is a conservative
sampled connectivity check, not an exact boolean or complete self-intersection
proof. Independent exported-GLB CPU renderer verifies finite positions,
Ground marker and zero degenerate triangles; actual 3-angle geometry inspected.
Original sharp paddle silhouettes were rejected and corrected into fuller,
rounder layered boughs. Still pending: human asset-side selection in gallery,
true Bevy forest terrain contact/lighting and crossfade, performance, native
release-platform material/shader review. No claims of those checks are made.

Re-run connectivity:

    python3 -B art/vegetation/conifers/validate.py
