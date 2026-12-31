# V2 original village detail physical support

Baseline 4dedc3f9. This adds a **V2-only** physical adapter to the existing native `WorldSupport`, not another scene/collision authority. No old profile, terrain, roads, cabin transforms, frost marks, progress or resident lifecycle changed. All ten source insertions are guarded as V2 detail support; stripping those sections from normalized Git source reproduces all 60,961 original bytes exactly.

## Authored source and contact model

Read the nine actual approved *base LOD0* original GLBs at this baseline from Git. Decoded indexed POSITION triangles (buffer offset, stride, index component width), welded UV seam positions at 10 micrometre precision per primitive, grouped triangle-connected components, then transformed every referenced position through its scene-node TRS hierarchy. Each component's measured body-local envelope is conservatively rounded outward to integer millimetres (+1 mm each side). No entire model as one artificial block, no fabricated houses, doors, entries, or frost collision. The base LOD0 is the fixed physical source independently of current visible LOD. Runtime checks exact actual source byte count and FNV64 before a model's static contacts may be used. The existing native asset publisher must separately validate current visual and frost source.

| Original stem | Source bytes | FNV64 | Component contacts |
|---|---:|---|---:|
| brunnen | 468252 | a211215806d6c96a | 89 |
| bank | 53980 | a59b4dd6ec3e1289 | 9 |
| wegweiser | 56400 | 558bef814a9b2d8d | 12 |
| hochbeet | 214020 | 983254a0b496f33f | 55 |
| laternenmast | 73912 | d0feae0bd865536f | 16 |
| holzlager | 613516 | 3f0515485fabb6b0 | 221 |
| briefkasten | 34736 | 65b94b90608e7d27 | 7 |
| zaun | 44756 | 74129da9a95ee725 | 11 |
| zaun_pfosten | 13676 | 2161d74322b2326f | 2 |

422 shared static source components, maximum 431 for both benches per fully populated village; actual optional slots are a subset. Envelopes conservatively contain curved or sloped component surfaces; they are not triangle-exact concave colliders. Individual gaps between disjoint components are preserved; very small holes within a connected component may be conservatively blocked. Only two verified flat upper component faces allow stepped/falling floor support (horizontal source triangles cover nine 10%-inset sample points); the collision plane is the same rounded top. No guessed support from roof outline or any decorative snow. Native crouch/step/jump and representative rounded/slope contacts require actual playtest.

## Native adapter

1. Read the actual V2 `VillageDetailPlan` via the existing `plan_village_details` helper. Do not invent anchors or support omitted slots. Construct each corresponding `VillageDetailInput { id, frame: BuildingFrame {origin, right, up, back}, source }` from the exact published part pose (no alternate root yaw/lift; +1 m parent-local X for the endpoint). Resolve `VillageDetailModel::from_stem(part.model.stem)` and `VerifiedVillageDetailSource::verify(model, actual_staged_base_lod0_bytes)` once per immutable verified model; reuse the token across residents. It is an exact original-source witness, not a bypass for missing assets.
2. Only for profile-selected V2 and already loaded `VillageBuildings`, call `WorldSupport::load_v2_village_details(terrain, layout, &village_v2, &parts)`. It checks canonical regenerated V2 layout, existing resident building IDs/models, actual terrain seed/settings/ground and dry anchors, exact role/pose/unit heading, maximum lift, distinct stable slots, and compound parent+endpoint membership. Malformed transaction leaves previous admitted support untouched; missing source requires withholding the paired visual and its support (both fence parts together). Do not use partial sets to disguise missing required source readiness; native frame publication and visual visibility must be atomic. Any normal village replacement or unload also invalidates its old detail support. Use `village_detail_support(id)` for current actual resident physical witness. As before, selected runtime must carry support into its authoritative and near/far/peer resident rebuild via the same adapter; no invisible collision or scene-only decoration.
3. Existing `blocked`, `station_blocks_body`, `movement_blocked`, capped `support_radius_for_foot`, normal-Base vehicle exterior + budgeted chassis box queries consume those admitted contacts. No changes to legacy terrain-only support-radius semantics. Endpoint/body sweep uses existing continuous swept-circle versus box routine with vertically clipped actual component, plus small radial frame correction; per-prop sweep envelope rejects remote props before any component scan. Vehicle OBB uses existing bounded SAT box helper, charging the same interval budget. Floor queries are opt-in only after admission. Each query visits O(resident parts), each candidate at most 221 precomputed static components; no GLB decoding, allocation or whole-planet scan in the hot path. No new model data copies per resident; bounds and source tables immutable.
4. This lane does not spawn native scenes; Doti's current stream/render/frost assembly must wire this physical handoff, staged assets, opaque geometry shrink, exact stable near/far renderer IDs and source proof before enabling details. Rejoin/save/Koop and native complete E250 are still open. Support body_pose validation intentionally consumes only planner-accepted exact poses; the upstream planner remains the authority for road/door/terrain clearance and measured foundation lift.

## Validation

- Original binary audit 9 streams/422 connected components, explicit source digest for each. Source syntax parse and Git diff check clean.
- Actual direct cached Rust module harness: `authored_fence_keeps_actual_open_air_below_rail` and `source_identity_and_sparse_component_bounds` pass (2/2; 43 unrelated tests filtered). Real source WorldSupport, terrain, layout and original support modules compiled with already cached glam/fastnoise/serde/toml; no Cargo or GPU. Temporary source-only CPU harness supplies the original tracked station fixture not materialized in sparse worktree.
- Native actual village visuals, real foot/vehicle contacts, frost, save and cooperative near/far lifecycle remain mandatory. No claim that V2 details are yet visible or fully accepted.

- Actual medium selected V2 seed 42 direct cached CPU probe: 6 villages. Real Git original GLB source-token acceptance plus truncated-source denial, resident load, through-sweep hits, offset sweep clears, duplicate transaction atomicity and unload removal passed. Fixture explicitly uses matching medium recipe graph 56/24, additional links 5, vegetation subdivision 8 and face resolution 262144. No GPU or Cargo.
