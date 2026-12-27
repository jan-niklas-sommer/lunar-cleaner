# Original Cozy geology and woodland floor candidates

**Asset candidates only (E226 / E239), not wired into the live game.** No original files, runtime registry, terrain, biome distributions, collisions or shaders changed. Existing IDs are preserved as candidate keys, pending side-by-side game approval. Source GLBs are original procedural geometry, no texture or shape was copied from an existing mesh. Our new original source and models are provided as CC0-1.0, matching E107's original asset convention.

## Reference and design

Inspected E92 native game [sun overview](../../../docs/review/e92/sun-overview.png), [shade overview](../../../docs/review/e92/shade-overview.png), and actual original stone/basalt GLB bounds and manifest. Reference rocks shown as moss-tinted, faceted silhouettes with broad clear planes among pine/birch forms. E226 calls for friendly stylized 3D, readable silhouettes, soft organics and warm/cool contrast. Preserve conservative entire-footprint dimensions instead of copying source shapes. E107's basalt silhouettes suggested separated polygonal uprights. Initial generation was rejected visually (regular egg-like geometry and continuous painted stripes); refined irregular beveled shoulders/chipped/raked crowns, discontinuous integrated mineral bands and weathered moss/lichen faces. Basalt's six sides have actual narrow beveled corner facets at LOD0. Independent root review prompted distinct angular block and chipped oblique wedge for stone_a/b, lower LODs preserve eight primary corners, and triangular exposed mineral fragments replace straight painted bands. Log and stump now have uneven fracture lips and eccentric growth rings with local interrupted weather staining. All patches belong to the same contiguous mesh, not additional decals. Fallen log has continuous bent bark hull and genuine annular end grain, irregular localized knot/bark patterns, offset actual bottom contact; stump's root flares form one connected shell and uneven top ring. Pebble/twig masses are independent ground contacts, not floating ornaments. No visual copies of source assets. Subsequent independently reserved moss-covered glacial boulder has a low asymmetric abrasion-worn silhouette, contiguous 12-corner faceted hull and irregular moss crown with alternating green sage/fern/earth clusters, subtle raised crown relief and fractured triangular edge transitions. It uses no secondary overlay shell.

| Asset (existing candidates retained by ID) | LOD0 / LOD1 / LOD2 triangles | max Y / footprint radius, m |
|---|---:|---:|
| stone_a | 112 / 80 / 64 | .9771 / .6010 |
| stone_b | 112 / 80 / 64 | 1.0034 / .7900 |
| stone_tall | 216 / 96 / 48 | 1.9434 / .5676 |
| stone_cluster | 648 / 288 / 144 | 1.5929 / .9675 |
| basalt_spire | 768 / 288 / 192 | 2.1513 / .7943 |
| basalt_cluster | 768 / 288 / 192 | 1.1015 / .8008 |
| fallen_log (new) | 828 / 312 / 128 | .6400 / 1.4200 |
| root_stump (new) | 560 / 192 / 96 | .8200 / .7400 |
| twig_pebble_group (new) | 1044 / 576 / 256 | .2200 / .5800 |
| mossy_glacial_boulder (new) | 168 / 96 / 72 | .6100 / .9700 |

All LODs match their preceding candidate's anchor, target max Y, conservative XZ circumradius, and buried min Y; old replacement targets exactly match E92/E107 manifest (not just within 5%). The preview prints total height including the buried foot, whereas the game manifest records max Y. Ground scene root identity, +Y up, metres. Closed nonmetallic materials with linear glTF base color factors converted from intentionally muted sRGB greens, slate/gray, ash/rust and warm wood. No external texture, all UVs explicit, flat normals for softened facets. Each true component independently grounded and closed; no overlay faces, accidental interpenetration, or invisible duplicate geometry.

## Build and verification

- `python3 -B build.py` regenerates deterministic 30 GLBs and `manifest.json` from source; specify model keys for partial rebuild.
- `PYTHONPATH=<preview-deps> python3 -B validate.py` independently parses **actual GLB bytes** (not the generator mesh), validates buffers, exact reported SHA/triangle/bounds, identity Ground, finite normal/UV/vertex data, normal orientation, paired directed edges, positive closed volume per mesh part, no degenerate triangles; actual triangle SAT with AABB broadphase checks non-adjacent self-intersection and distinct component intersection. 30/30 pass, **zero** intersection hits; all per-part lower points below y=0 per verification.json. Shared geometric vertices in the same shell are excluded as intended adjacency; no inter-component shared faces. This is static geometry, not an actual game/collision/render proof.
- `PYTHONPATH=<preview-deps> python3 -B silhouette_check.py` rasterizes emitted LOD shapes with identical projection per model and eight azimuths. Local minimum silhouette IoU target .80 passed by all: LOD1 min .891 and LOD2 min .812, best .995/.977. Detail budget decreases for every asset. Full measured arrays are `silhouette.json`. Dither/impstrict transition/actual moving camera remain E239's native responsibility.

## Viewed CPU previews (depth-buffer rasterization)

- [Initial nine LOD0 – nine models, three angles](review/lod0/review.png)
- [All LOD1](review/lod1/review.png), [all LOD2](review/lod2/review.png)
- [Root-review refinement: rock block, wedge, log and stump](review/organic-lod0/review.png)
- [New mossy glacial boulder LOD0](review/mossy-glacial-lod0/review.png), [LOD1](review/mossy-glacial-lod1/review.png), [LOD2](review/mossy-glacial-lod2/review.png); 3 angles each, minimum silhouette IoU .971/.937.

These are actual GLB geometry renders after final changes, with a CPU depth buffer; not Bevy lighting, terrain contact, actual crossfade, texture import, performance or gameplay evidence. Native active render/ground curve and E227/E239 integration remain open; the root evaluates aesthetic quality and the owner may approve/reject specific candidates. No public game release or status closure is implied.
