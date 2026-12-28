# Cozy equipment candidate pass | player gloves and decorative backpack

**Candidate-only, not active in Bevy.** Nine original derived GLBs, no runtime, gameplay, balancing, save, model registry, Studio, vehicle/tool or source-GLB changes. Created from existing repository-authored player/jetpack GLBs (E41/E84; see their READMEs), with the approved 44-model Nature Feldbuch as art-direction reference. Design: tactile field-kit rather than shiny sci-fi, low-poly soft outlines, warm ivory textile, deep pine/petrol green fabric, sage shoulder/knuckle pieces, small apricot identifiers, subdued mint status glass. The decorative pack is a fictional visual game prop only; no functional propulsion design.

## Construction and geometry

- Gloves preserve the actual existing contact shape, independently weighted flexible finger seals and rest rig. The detailed exterior dorsal markings, continuous cuff/webbing bands, reinforced fingertip color blocks and small cuff pad motifs are cuts/partitions of the original triangles, not overlapping decal surfaces. Rigid rounded textile normals are softened; the actual gripping surfaces and joint weights are byte-preserved where unpartitioned and spatially identical everywhere.
- Pack has a visually bordered cream field-kit cover, contrasting center badges and status display, padding/webbing accents, two color-blocked decorative side pods and the original connection interfaces. All new markings are partitions of existing triangles: no new material volumes, duplicate skins, coplanar decal overlay, or extra geometry envelope.
- The LOD triplets simplify the surface partitions, not the underlying body shape or skeleton. All named nodes, transforms, hierarchy, joint and empty-root anchors, and weights/inverse bind matrices survive unchanged. Numeric area conservation checked per rigid cut triangle aggregate, and full world bounds/area compared across each sampled motion. LOD1 and LOD2 retain major palette blocks where practical. Actual game-distance smooth switching is still a native gate; no runtime LOD claim.
- Local glTF coordinates and names exactly as original. L/R grip center root, four individual finger joints and four tip joints preserve exact translations and rotations. All 4 skinned flexible seals per glove preserve original accessors, indices, joint arrays and bind matrices. Original GLB binary prefix (including all existing bone data) is preserved. No new external protrusions introduced by surface partition geometry. Existing physically intended palm/finger padding and rear mount interfaces remain.
- Pack GPU rest anchors remain the original `Back_Mount`, `Joint_Nozzle_R/L`, `Nozzle_R/L`, `Effect_R/L` decorative names. Code never changes motion or emits anything. Source and candidate pack have identical world geometry under the original visual pivot range. Candidate geometry not asserted free of every imaginable source overlap; it does not add a new volume.

## Reproduce

From repository root, `python -B art/infrastructure/equipment/build.py` (standard-library only). It opens actual active source GLBs, generates all nine candidate GLBs, independently reopens exported files, checks geometry and hashes, builds comparison/pose/LOD contact sheets. Optional cross-worktree comparison: `python -B art/infrastructure/equipment/fit_review.py --host-candidate <path-to-new-host_lod0.glb>`. It only reads the counterpart original.

| Asset | LOD0 tris | LOD1 tris | LOD2 tris | Named nodes | Skins |
|---|---:|---:|---:|---:|---:|
| hand_l | 3288 | 2170 | 1672 | 26 | 4 |
| hand_r | 3288 | 2170 | 1672 | 26 | 4 |
| jetpack | 4896 | 3076 | 2336 | 37 | 0 |

All 9 exports: finite coordinates, indices in range, zero degenerate/duplicate triangles per mesh node, exact named hierarchy and skins, exact original binary prefix, normalized skin weights. `metrics.json` contains exact hashes and source vs candidate areas/bounds. Runtime-shaped finger pose tests use base joint curl and the actual .76 distal factor; rest plus 7 numeric curls including normal runtime .12/.28/.40/.46/.52/.56 and deliberately extended .72 check. 24 mirror cases check identical reflected bounds and total area. Decorative pack: rest plus 5 actual visual pivot samples. A consecutive generation with `--skip-previews` produced all nine byte-identical hashes.

## Actual independent visual evidence

Under `review/`:
- `hand_[lr]-original-vs-cozy.png`: first row original, second row detailed candidate; actual exported GLB three views on consistent neutral light.
- `hand_[lr]-pose-sweep.png`: two viewpoints at .12/.52/.72 rad, including mixed-weight deformation from actual binary skin accessors (not only a stand-in mesh).
- `jetpack-original-vs-cozy.png`, `jetpack-pose-sweep.png`: three views plus 0/-.12/-.24 visual pivot samples.
- `*-lod-review.png`: actual three LODs from the same framing/angle.
- `jetpack-avatar-fit.png`: actual original host + original/candidate pack at production avatar mount, old top/new bottom.
- `jetpack-new-host-fit.png` + JSON: actual isolated new Host candidate from the player package, hash locked to the exact reviewed GLB. Older row original suit + original pack; lower row new suit + new pack in sampled canonical stride positions. Independent broadphase + exact triangle SAT at 6 canonical no-tool locomotion/visual pivot pairs (strides -.43,-.215,0,0,.215,.43). At each sample 1,034 candidate triangle broadphase pairs actually checked: no surface intersections with arms, legs or helmet; only expected existing overlapping rear mounting panels, padded cradle and webbing. New host rear panel is part of the intentional mount region. Such contacts are listed and not dismissed as numerical noise. Visual fit evidence inspected, no visible external protrusion or color clash. This is sampled CPU geometry, not an all-motions native acceptance.

All evidence is actual GLB triangle rasterization with depth testing, linear-color-to-sRGB conversion, real exported skin weights/inverse bind transforms. No native Bevy import, physics, user game or shader performance test was run.

## Remaining integration gate

Native Bevy load of exact candidate triplets; actual ego hand/rest/closed grip with visual tool poses; first-person motion/partner close-up, native host and guest pack fit through real movement and normal gameplay, shader/lighting, actual LOD transitions/performance. The model/skeleton width, contacts and simulation remain unchanged. Candidate-level visual review is not final project-owner approval or native integration. No ticket closed, and no existing source licence changed. Assets derived from original repository work; no outside models/textures/sounds or downloads.
