# Native Cozy asset-gallery catalog

Snapshot: base b5d05493 (includes E240 latest blockhouse a4656873). The Bevy
gallery reads src/cozy_asset_catalog.rs. This inventory is not a claim that the
assets have all been integrated into the production gameplay scene.

| Model family | Distinct gallery entries | GLB stages |
| --- | ---: | ---: |
| Approved vegetation | 44 | 132 |
| E240 robots, supply, player, equipment and buildings | 25 | 75 |
| E226 vehicle/tool models (5 vehicles, 13 tools) | 18 | 54 |
| Discovery models | 7 | 7 |
| Distinct terrain formations | 4 | 7 |
| Total | 98 | 275 |

Each source-map.json record connects the exact original path and SHA-256 for
each stage to its intended runtime path relative to the Bevy asset root.
Hashes represent the authoring input before any integration-specific canonical
conversion. All source files existed in b5d05493. All 98 LOD0 hashes are
distinct and all 275 canonical paths are unique. Discovery and terrain assets
only advertise the LODs actually supplied. Older early/heavy/work/transport
fallback variants of E226 tools/vehicles and registry/seat debug geometry are
not shown again. The terrain basalt_cluster and nature basalt_cluster are
different meshes with different hashes, dimensions and intended roles.

## Framing and validation

The catalog uses actual transformed LOD0 scene bounds read with trimesh 5.2.6
in CPU-only mode, not a guessed uniform unit cube. These bounds are in scene
coordinates including non-centered building roots. Center is the midpoint;
extent is the maximum of the three full dimensions, not a radius. The viewer
can center on the bounds without changing the source asset's anchor geometry.
Bounds are static, not animation-swept bounds. All finite and positive.
Vegetation keys equal the 44 approved qa_status and geometry_report records.
The comparable E240 and vegetation source review bounds agree within 1 cm
except workshop_left and workshop_right (6.6 cm); measured scene bounds are
used in all cases. For E240 each of the 75 source file hashes independently
matches its manifest. Validation at this point concerns authoring source and
catalog consistency; runtime load, visual and production acceptance remain
separate integration gates.

## Shot-texture audit

The E240 manifest explicitly describes original procedural geometry without
textures. Its entire infrastructure deliverable contains 75 GLBs, none of
whose glTF JSON includes an image. The other raster files are 72 review JPEGs,
not shipped textures. The only shot.py file is a quick screenshot helper
whose usage is "Schnellansicht: python shot.py ziel.jpg ...". No new projectile,
muzzle or shot-animation texture is delivered by this Claude package, so no
such texture should be invented or treated as integrated. Existing UI catalog
icons are not effect textures either.
