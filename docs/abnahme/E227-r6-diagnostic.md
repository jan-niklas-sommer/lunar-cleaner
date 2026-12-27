# E227 R6 – real basin geometry/field-overlay diagnosis

## Scope and evidence

Read-only review of native R5 commit 94613cc (same camera/capture as R4). No physics,
economy, ownership, model, shader or production mesh modifications in this delta.
Native witnesses:
- C:\dev\eisplanet-graphics-target\e227-native-94613cc-smooth\results.json,
  stderr.log, before/thin/released\view.png (1280×720, frame 420, opt-in smoothing).
- Executable SHA256 F16459460F7E2961C332495F06823007F30D3478D496C3116EE9FD94C1DE66FD.
- R4 comparison C:\dev\eisplanet-graphics-target\e227-native-eb21596-smooth (prior
  comparable capture; the R4 study also stores 329ab2a-smooth).
- Reported matched R4/R5 thin ROI mean absolute RGB difference 0.002, pixels
  differing >10: 0.00768%. This is **not** a meaningful observed visual fix.

Same root identity, physical position and camera across native phases. Native thin
714.465309 m³ removed / 20762.526985 earned; root remaining 5.389 and 2.311 m.
Released 1696.883892 m³ / 51076.762250, both root remaining 0, actual released
models on original ground anchors, forward physical SIGHT gate min clearance
0.065 m. Before no removal. These are valid physical/accounting and placement
receipts; not per-pixel proof of a smooth actual submitted rim.

## 1. Pale diagonal sheet across exposed ground: selected-field overlay

The diagonal survives through the **bare brown bed** in the released screenshot.
The HUD explicitly selects H881 (ZielFeld 881). ice_layers.wesl:477–493 computes
selected = hex == params.y, selected border width at least 0.105 m (ordinary:
0.047 m), mixes teal with indicator and independently adds selected teal
emissive. Both paths apply also on the bed.

To test rather than guess, I reconstructed the exact grid ordering from
PlanetGrid (22 subdivisions, 4,842 fields; radius 2,000 m, target field area
10,000 m²) and projected the actual screenshot camera:
- eye (406.5282912672072, 1735.1696633463912, 949.1879147402093)
- target (404.2622435978041, 1722.3625720581076, 941.3366687683205)
- distance 15.1920578796 m, actual default vertical FOV 75°, focal 469.161 px,
  radial camera up per place_view.
- roots H899 A=(402.39000552662384, 1723.3990306578335, 939.6234793595262),
  radial ground position 2003.7250855304 m; H881 B=(405.9529280500445,
  1720.5526031103816, 942.6271052646626), radial 2003.408320698 m.
- Shared chart plane unit normal = normalize(center(H881)-center(H899)).
  Signed distances at the roots −0.6050823 m / +3.2671697 m, at eye +0.5673391 m.

Numerical CPU screen-to-body projection onto the **mean actual root bed radius**
(not a claim of exact per-pixel bed height) produced:

| y | observed teal x | plane predicted x | RGB | signed dist m |
|---:|---:|---:|---|---:|
|254|481|479|153,175,175|+0.05965|
|280|505|504|153,175,174|+0.02140|
|385|608|607|159,177,175|+0.01324|
|420|643|642|158,177,175|+0.02613|
|450|673|671|159,177,174|+0.03704|
|480|701|701|158,177,175|+0.00130|
|515|737|735|161,178,176|+0.03709|
|537|759|757|158,177,175|+0.04488|

Every sampled point lies **on H881's side** and inside the selected shader
0.105 m material border; ±8 px controls are brown (~159,155,145). Avoid the
occluded y340 tree. This is strong measured evidence that the conspicuous
straight diagonal is intentional *selection visualization*, not the claimed
geometric hole. Note this does not prove every pixel has one owner or exclude
an unseen mesh seam: those need the actual mesh ray witness below.

**Minimal production recommendation** (E200 shader owner informed): gate both
teal material indicator blend AND separate selected-border emissive by the
optical organic-mode *bed* condition, not by whether an active H881 target
exists. On bed with E227 optics/natural mode, suppress the artificial line;
keep ordinary legacy presentation, HUD/crosshair, aim, and icy selected
visualization unchanged. Keep mask and authoritative volumes untouched. No
shader change included here; do not make a second independent patch.

## 2. Dark wall facets/triangles are a different problem

Projecting representative dark wedge pixels to the same mean bed radius and to
mean bed+8.8 m (native initial thickness 8.413/8.799 m, approximate radial
endpoints, **not an exact physical ray**) gives:

| pixel | H881-side distance at bed / upper sphere m | RGB |
|---|---:|---|
|638,100|+7.686 / +3.667|81,107,128|
|655,64|+9.037 / +4.255|81,107,127|
|676,107|+8.445 / +3.998| |
|734,42|+11.586 / +5.364| |
|660,161|+6.677 / +3.229|58,75,93|
|618,156|+5.775 / +2.836| |
|422,180|+0.397 / +0.493| |

The first six are well inside H881 on both radial endpoints, orders of
magnitude outside the R5 **0.0125m half-cell chart-rim collar**. It is not
credible that expanding that shared-chart collar alone would visibly correct
all these facets. The native review cuts a deliberate three-depth basin with
radii 10.245, 8.845, 7.395 m and final 7.245 m clear region; some of this
wall structure may be actual authoritative radial steps. Do not remove
legitimate walls or change mass/contact merely because the screenshot looks
angular. A test of screen rays against actual submitted geometry plus the
authoritative DepthSurface is needed.

## 3. Why the old CPU R5 test passed

b80dbf2 changes canonical_boundary_refinements (extra edge intervals only
when changed-edge selection is nonempty), chart_collar_pieces on
render_natural_pieces (half a CELL_M). It does not change the actual exact
clipped-cell path:
- volume_view.rs:4396–4782 exact_patch_mesh_with_plan, top_polygon,
  shared_edge_stitch, boundary_skirt, stitch_profiles.
- volume_view.rs:1618–1668 coarse_rect_with_edge still uses a center fan to
  the boundary profile, so an interior long radial/tangent edge is unchanged
  by matching rim knots alone.
- volume_view.rs:9811–9939 target_patches_guarded_impl bounds exact ownership
  to 64; high-view rim allocation is bounded. Rest still drawn by a field
  background. Current field swap atomically publishes its planned owners
  (10191–10239), which is good and must not be bypassed.
- e227_r5_seed42_actual_macro_wall_reaches_chart_in_half_cell_collar
  (6870–7025) starts with actual DEPOSITION seed42 high/low neighboring
  columns, but constructs a synthetic triangle whose third vertex is 0.60 m
  inside; asserts shared wall endpoint span and calls partitioned_field_mesh
  with empty exact ownership mask. It is a useful isolated collar test,
  **not** real basin R5 visual acceptance, no exact owner, no affected
  interior screen rays.
- e227_basin_actual_published_rim_lod_refines_visible_native_contour (6333)
  approximates the broad and final cuts, not the thin caps; checks leaf
  sizes/ownership, not the ray crossings at the native screenshot.
- Current native mixed review calls its real prepare_basin, thin_pair and
  actually_heat at frame≥75, observes through frame420. The existing E99
  review_scanner_meshes excludes this scene family (case filter
  9065–9069). Old native logs therefore do **not** provide exact entity /
  triangle ownership at these dark pixels; no fabricated owner assertion.

## 4. Concrete next single native review, no new GPU diagnostics loop

New opt-in, read-only module src/planet/rim_diagnostics.rs:
- Add pub(crate) mod rim_diagnostics; to src/planet.rs centrally.
- At the **same mature e227-basin frame as PNG** (420 in existing capture),
  immediately after final transform/visibility publication, root calls
  crate::planet::rim_diagnostics::trace_native_basin(world, frame, case).
  The existing mixed review frame is reached through review_volume.rs; the
  hook must use the final published transform rather than inventing a camera.
  Module additionally gates EISPLANET_E227_R6_TRACE=1, review PNG and exact
  e227-basin case prefix. Pass the same native review env/input/seed/FOV.
- This intersects 31 native rays (seven wedge pixels, eight teal samples
  + 16 control pixels) with actual transformed visible triangle meshes using
  the same front-face Möller–Trumbore as E99. It tracks nearest submitted
  terrain and second distinct terrain entity plus closest possible prop,
  actual UV packed face ID, selected material field and interpolated border,
  triangle maximum edge/radial span and normal, actual physical DepthSurface
  contact/distance, and actual review_patch_publication owner/stage state.
  No mesh or simulation mutation, no GPU readback, no persistent jobs.
- Main camera, viewport, missing assets and unsupported terrain candidates
  are explicitly noted; a missing contact or unsupported cause is not
  successful proof. CPU submitted front faces do not prove GPU blending,
  shader displacement, alpha cutout or shadow behavior. Read together
  with the native PNG.
- Run pure archived projection and frontface intersection tests
  (included; not run by this worktree to avoid competing central Cargo).
  Root can also invoke trace from the headless existing native-model fixture
  once actual mesh transforms/visibility have propagated, without a new
  simulation / ownership approximation; native comparison remains the
  real screen acceptance.

**Minimal conditional correction after actual trace:**
1. If nearest submitted terrain t agrees with real DepthSurface t within
   ~0.05 m (two fine cells), do not label it a hole or flatten the legitimate
   terraces. Improve material/normal/art on the actual physical fan with
   a targeted close boundary acceptance; shader bed line independent.
2. If substantial false foreground/overshoot is in an interior
   unrefined partitioned/far owner, split *only that high-gradient interior
   tile* into existing natural polygon/depth samples under the existing
   bounded coarse/fine rim budget, retaining the frozen publication plan.
   Another chart collar is not the measured fix. If a long face already
   belongs to the exact/stepped interface, repair only that strip with
   canonical physical fan samples/clipping of the same responsibility.
   Do not add a competing mesh owner or change underlying volumes.
3. If publication shows stale dirty/wanted field/patch or overlapping
   owners, fix that queue/publication responsibility first; changing
   geometric taste will not repair an obsolete draw.
4. If actual mesh and physical agree but nearest prop or shader material
   dominates the pixel, fix only the presentation. Color delta alone
   cannot classify geometry.

End acceptance remains real same-camera native visual check plus physical
agreement, unchanged mass/accounting, stable exact ownership and field
coverage, not a second local simulated-graphics proof.
