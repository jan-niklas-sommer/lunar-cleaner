# Cozy robots / vehicle helper (E46 candidates)

**Isolated art proposals only.** Seven real GLB files in this folder. The active
`assets/models/bots/` originals, existing trim sources, Rust runtime, balancing,
`E46` / `E62` tickets and Doti's Studio remain untouched.

Reference: existing E46 native Bevy `assets/models/bots/bevy_contact.jpg`, old
GLBs / `tools/model_art.py`, their actual `src/models/bots.rs` pose/indicator
contract, and the approved E226 nature gallery. The compact fictional ice-work
robots use warm ivory mineral enamel, sage/petrol, restrained honey identifiers
and a real rounded annular tracked belt surrounding the legacy three axle hubs.
The large worker has three existing articulated utility heads and a distinct
two-tone divided maintenance hatch with protective side strips; the small one
has a single petrol hatch. Front/rear status panels seat into a shaped saddle,
not a floating sticker. A thin seated hatch gasket has a uniform contour;
the upper deck finish shares exact hull boundary vertices. The old cable
crossing the moving head is replaced by a fixed protected sleeve and a visible
bearing interface. The helper is an insulated seated operator in cream/teal
with a textile-border shoulder patch, amber identity panel and rounded pack;
its existing pelvis, camera, joints and all ten weighted skins are preserved.

## Rendered GLB geometry and performance budget

| Candidate | Original triangles | LOD0 | LOD1 | LOD2 |
|---|---:|---:|---:|---:|
| kleiner_roboter | 3,748 | 8,688 | 5,696 | 3,312 |
| grosser_roboter | 5,148 | 11,500 | 7,324 | 4,084 |
| helper | 9,320 | 10,216 | — | — |

LOD1 simplifies arc/tread details and fasteners; LOD2 drops fine trim ridges
and reduces round mesh segments, preserving six wheel joints, all utility
head pivots, panel visibility/material control, Ground/Effect/Nozzle anchors
and the split hatch silhouette. No nominal size change: projected max x
narrows 1 mm (0.001 m) per side for the small worker and 3 mm for the large;
all other outer envelope axes match to the floating-point tolerance.
Existing legacy contact-floor offsets (0.013 m / 0.039 m) remain unchanged.
The helper retains one real skinned LOD, intentionally not an unsafe static
decimation of the seat/hand rig; tested change of silhouette is under 2 mm.
Candidate LOD0 triangle budgets increase, so native dense-scene budgets and
actual LOD/crossfade tuning cannot be inferred here.

## Actual independent QA and revisions

`review.py` opens GLB bytes, parses actual vertices, indices, world hierarchy,
textures, node and skin matrices; checks finite/index/normal data, duplicate
triangles, nonzero triangle area, legacy named transforms, stitched closed
oriented edges and positive signed volumes of both belts and the exact
hull/deck shared boundary. Zero degenerate or duplicate triangles in all 7
files, 0 bad oriented welded belt/deck edges. Rebuilt actual five X-pivot
poses per head covering -0.105 to +0.105 rad; the small head has minimum 5 mm
fork / 20.30 mm beam gap, the large 15 mm / 60.89 mm in authoring units.
Full 360 degree wheel rotation follows from actual radius vs fixed hub cap,
and at least 28 mm / 84 mm X gap to the annular belt. Intentional axle/bearing
and attached padded/structural interfaces are excluded from arbitrary
inter-component intersection claims. Exact helper joint paths, TRS, ten
inverse bind matrix streams and normalized skin joint/weight byte arrays
match the shipped original; deep elbow deformation is actually evaluated on
the exported CPU mesh, not a fictional pose screenshot.

Early root/self-review flagged black triangular slivers below roof, insufficient
small/large distinction, front/back status standoff. An untextured diagnostic
of actual geometry showed no structural roof hole. Changed to shared-edge
upper deck material, seated gasket and attached saddle; divided the large
hatch. An oriented-edge test also caught initial reversed annular belt sides;
fixed winding, rebuilt, and reran all checks. Final actual images were read
and inspected from multiple angles after these fixes.

[Before/after full actual CPU comparison](review/comparison.jpg);
[LOD evidence](review/lods.jpg); [actual movement and weighted elbow](review/motion.jpg).
Individual reference views are the `review/{stem}_{front,rear,side,low,high,bend}.png`
files where applicable, plus `{stem}_lod{n}_front.png`. These are independent
depth-buffered rasterizations of reopened GLB geometry with sampled base
texture color, not Bevy real-time PBR. `manifest.json` contains exact
concatenated ordered GLB hashes and CPU metrics for gallery binding.

The existing E151 binder applies the project UV/tangent atlas to the actual
matching named body, hatch, fictional optical ring and heat/collar surfaces.
Used unchanged original project textures, embedded in each GLB for portability;
no third-party materials, modified project trim or new external assets. Explicit
`E151_Enamel`, `E151_ExteriorPanel`, `E151_OpticalRing_Warm`,
`E154_SootExterior_tech` and `E154_HeatFinish` material semantics and
zero passive optical emission preserved. Other geometry uses clean
authored PBR colors. Use/credits follow original repository.

Reproduction from a complete checkout:
```powershell
python -B art/infrastructure/robots/build.py
$env:PYTHONPATH = '<isolated numpy/Pillow review environment>'
python -B art/infrastructure/robots/review.py
```
Original project model_art and finish.py are read as libraries; build writes
only this candidate folder. The seven GLB byte hashes were also checked to
reproduce exactly on a second deterministic build.

Remaining before any active asset replacement: root and human visual approval;
real native Bevy skin/atlas and dynamic status/optical/wear shader verification;
actual contact slope and terrain/ice movement, multiple robot instances and
LOD transition; seated helper head/knees/hand/seat clearance in all three
working machine cabins with actual animation; native performance; Koop state
and full ticket acceptance. No native results are claimed by this isolated art.
