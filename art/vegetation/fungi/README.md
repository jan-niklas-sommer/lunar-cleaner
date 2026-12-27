# E226 vegetation candidates: fungi

Six original Cozy fungal model families, generated locally from analytic geometry without external meshes/textures. Candidate package only, CC0-1.0; production registry and materials are unchanged. Reference: existing E92 sun overview, E107 native ground capture and the three existing nature fungi meshes. The goal is a warm hand-sculpted silhouette (curved tapering stems, lobed caps, radial underside folds), with muted lilac, teal, ochre, cream and sage. Cap coloration is subtly varied with smooth vertex color rather than hard flat paint bands.

| Candidate | Existing role | Height (m) | Horizontal radius (m) | Triangles LOD0 / LOD1 / LOD2 |
|---|---|---:|---:|---:|
| `fungus_spire` | Replacement candidate | 3.8304 | 1.5962 | 2192 / 1368 / 440 |
| `fungus_canopy` | Replacement candidate | 3.1752 | 2.0282 | 2192 / 1368 / 440 |
| `fungus_cluster` | Replacement candidate | 0.9072 | 0.5675 | 4224 / 2732 / 920 |
| `fungus_luminous_group` | New candidate, small accent group | 0.58 | 0.49 | 2400 / 1508 / 560 |
| `fungus_low_mat` | New candidate, low ground cover | 0.38 | 0.71 | 2832 / 1740 / 696 |
| `fungus_coral_cluster` | New candidate, branched colony | 0.62 | 0.44 | 4516 / 2484 / 1904 |

All models are metres, +Y up, root node `Ground` at origin, with slightly buried roots. LODs preserve maximum top height and radial footprint; coarse levels reduce ring and radial segment counts. The luminous group's narrow rim has a modest emissive factor, not a light entity. There are no texture dependencies, transparent planes or external URI references. Each mushroom has one connected closed stem/gill/cap surface; the fungal mat deliberately overlaps the roots where they emerge from its top. Distinct mushrooms are separated in sampled horizontal sections, including cap versus adjacent stem.

## Reproduction and checks

From this directory:

```sh
python3 build.py
python3 validate.py
# With NumPy and Pillow locally available:
python3 preview.py --size 300
```

`manifest.json` records exact dimensions, material names, binary size, SHA-256, serialized unique vertices, triangle counts and closed positive signed body volumes. `review/validation.json` checks GLB structure, hash, indices, finite attributes, unit normals, edge closure and sampled pairwise separation. The separation method compares conservative convex hulls of horizontal sections with a separating axis test at sampled heights, including vertex levels. It is not a continuous proof of absence of self-intersection. Minimum sampled clearance across LODs: spire 0.228121 m; canopy 0.54584 m; cluster 0.054379 m; luminous group 0.13819 m; low mat 0.133325 m (root/mat joins excluded intentionally). Cluster spacing was adjusted after an initial negative-clearance result, then revalidated.

`review/*_smooth.png` shows the actual serialized GLBs with smooth normals and vertex colors in three angles (including gills), three LODs each. The sibling review folders show an independent CPU geometry render; reference folder shows the original input meshes. All six sheets were visually inspected. These are CPU previews, not native Bevy screenshots. Native importer, material interpretation, distance LOD swaps, shadow/lighting, terrain contact, runtime draw-call budget, and user art approval remain integration gates. This submission does not close E226 or install any model into gameplay.

The coral colony uses a smooth implicit union of tapered branch paths, extracted via conforming marching tetrahedra (`coral.py`). Its tips thicken organically and join a single root; all three meshes have one connected component, consistent edge orientation and Euler characteristic 2. There are no separate shells to clip at the branch junctions. The initial coarse sampling split off tiny components; the final LOD2 sampling was tightened and connected topology verified. Smooth field-gradient normals and one vertex-colored PBR material preserve the clay-like color gradients without geometry decals, emission or lights.
