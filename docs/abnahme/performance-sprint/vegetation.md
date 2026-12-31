# Performance sprint – vegetation snow and icicles

Baseline: e5fc3eb2, production standard proof and user's last playtest. Logs report about 493–500 caps / 435k–445k support/render vertices, plus about 234–243 tree icicles. The approved frozen GLBs, cap face budget, coverage function, material, UV, tint, LODs, occlusion and confirmed authority are unchanged. This package deliberately does not arbitrarily remove frozen visible leaf coverage just to hit a vertex count.

## Exact-quality CPU and geometry changes

- Rank exposed faces with deterministic partial top-K selection, then sort only retained faces. Score ties still use original enumeration order, reproducing the former stable sort. Work O(N + K log K) rather than O(N log N). Clamp K to the existing conservative 15 vertices/face allowance before ranking. No frozen selection changes.
- Build the cap edge-incidence table only when a transition really requires refinement. Skip subdivisions for triangles wholly contained in the zero-coverage core of a single actual mark: each ellipsoid is convex, so all interpolated base (or full-extrusion) samples remain fully dry. The 0.6499 safety margin is below the existing canonical 0.65 threshold. Keep the existing transition resolution and atomic shared-edge fan splits. A formerly eligible isolated 0.4 m triangle with a 0.7 m full-cover confirmed mark now adds zero vertices; a smaller 0.10 m mark crossing its surface still refines. Existing whole-cap frozen geometry unaffected.
- On partially melted caps omit render-index triangles whose three exact animated vertex mask values are zero; these had no visible fragments or picker contact before. Retain every mixed triangle, full CPU topology and mark/anchor state, and restore indices exactly on re-cover/revisit. Fully clear entities remain hidden with their existing valid buffer. Actual render triangle count and contact range follow the compacted buffer. No fabricated zero, no new mark ledger, no alpha fade.
- Ordinary animation mutates existing position/color vectors (28 bytes per vertex) rather than recreate position, normal, UV, tangent, color (64 bytes per vertex) and the entire index vector. This is 56.25% less vertex stream data constructed, plus the old index copy avoided until topology/mask changes. No change event when no shown position/coverage changed. Conservative full-depth bounds are unchanged on ordinary animation. Bevy may still re-extract full buffers; GPU upload improvement not claimed absent measurement.
- Cache confirmed coverage reads by exact point bits for one marked-cap refresh only. Top/rim/bottom charts intentionally share physical samples. A single isolated cap triangle has 15 render anchors; old route made 30 calls, zero-depth reuse makes 24, marked refresh memoization reduces to 6 unique base/full points (80% less than old route). Unknown reads keep prior fail-closed behavior; no cross-frame cache or authority change.
- Directly filter native scene queries without allocating an intermediate scene vector or string copies. Cap source no longer allocates names per current resident; derive checks the actual named scene only when needed. Icicle suffixes are fixed strings rather than per-scene format allocations. Existing source/readiness verification, actual anchors, transforms and cone visuals preserved.

## Regression and actual gates

Four new geometry unit tests cover unchanged stable ranked prefix, no refinement in completely dry interior versus actual transition, reversible exact masked triangle omission, and full-rebuild equivalence of in-place animated streams. The new cap fixture counts unique confirmed physical samples and checks identical positions/opacity. Existing skirt/UV/edge-fan and native original-GLB geometry tests remain required. rustfmt parse checks all three source files and git diff --check pass; no cargo/native/GPU run by this package due coordinated shared runner/disk budget. Central run: existing real `forest_global_vegetation_caps_cpu` tests and integrated standard/HD native playtest; verify same camera before/after, no changed frozen silhouette, correct local cap contact after melt/rebase/revisit, no gaps and no pop, capture triangle/vertex counts and p50/p95/p99 frame times. Do not claim FPS, GPU upload reduction or complete E250 acceptance yet.

`global_peer_open_ground.rs` pins source bytes for a gated original/fixed-pivot optical profile (`MOTION_RECIPES`, includes cap-native and cap geometry). This is an intentional source change; core integration must reconcile/renew actual geometry review before any fingerprint change rather than silently bypassing the gate. No edit outside the reserved paths.

## Walking-stutter: exact unscaled source exposure reuse (31.12.2026)

Read-only actual Chrome CPU evidence, original `890c07a0` matched async-road capture: `game_object_frost_sync` 854 calls, p50 3.834 ms, p95 7.008 ms, max 382.624 ms over the entire trace (including startup, not attributed to a successful walk), 3916.6 ms exclusive. The current `35c2748c` attempted-walk log shows 500 source roots / about 383–386k cap vertices with mark revision 0; after the initial build the cap count drops to 497–499 and returns to 500 on actual decor changes. The attempted movement proof itself delivered zero offered input frames, so this is not a successful walking FPS witness. Final approved original HD asset headers show up to 79,620 real source triangles at LOD0, 22,635 at LOD1 and 4,103 at LOD2. A single main-thread frame can formerly derive up to two such high-detail LOD0 caps or sixteen LOD2 caps; repeated authored meshes redo full extraction and local height-field exposure even though the unscaled source is identical.

New exact bounded `ExposureCache` exists **only for one exclusive `GlobalVegetationCaps::sync` call**. Every source still undergoes its actual immutable active-geometry/scene/pose/asset identity and original vertex/index/node-limit checks. The reuse key is the full ordered vector of *actual Mesh AssetIds* and 12 exact f32 relative-affine bits, plus authored LOD and complete original `SnowStyle` fields (tree, grid, cap, depth). The relative chain excludes the instance root transform, exactly as the original extraction. Cached value is only the unscaled original `extract` + `exposed_faces` result. The actual per-instance scale, drift/score/ranking and the allowance-restricted top-K, source mark reads/refinement, cap alpha/anchor/mesh generation, source entity ownership, visibility and contact remain unchanged. No scale quantization, no altered art or LOD, no fake frozen/unmarked authority. Do not retain source face cache across frames; no reliance on deferred asset-change event timing. Generated cap assets written within this exclusive call are separate from the verified authored source assets. Capacity bounds: at most 16 cache entries, 120,000 retained face-vector capacity (~6.72 MiB at 56 bytes per face+below), 2048 retained primitive-key capacity; full cache takes the original uncached path and never reduces geometry. `CapStats` exposes source cache hit/miss/bypass for actual subsequent tracing.

Actual focused direct cached CPU test **1/1 PASS, Exit 0**: actual Bevy Mesh/Assets/GlobalTransform and unchanged source geometry functions; exact source face position/normal/area/below float bits and all actual generated Bevy position/normal/UV0/tangent/color attributes plus indices identical for three distinct per-instance scales. One genuine miss/two repeated same-model hits; different actual Mesh handles, primitive order, exact affine bits, style and LOD distinguish keys. Force face-cap overflow twice and entry-cap overflow: original extraction still returned, bounded cache untouched/uncached as required. This fixture uses a real Mesh-backed small deterministic source, not a loaded production GLB or full ECS hierarchy; no claim that integrated derive has been independently typechecked or native walking FPS improved. The actual unchanged geometry/material/cap-owner body is used in the test. Direct cached `rustc --test --edition 2024 -C opt-level=2 -C debuginfo=0`, one 39.1-MB executable, no Cargo/GPU/shared-target change. Local evidence `lc-cap-exposure-proof-20261231/proof.txt` SHA256 `570e7999bfa2d8aa0887c7184fcb26f3ffe86054fa0e9431e65d586ce57f18e7`, exact isolated proof source `probe.rs` SHA256 `be5c7d7ea834637dbd16ef152401b3f9e65d61649aa7e07dc6be0342972c60be`, actual geometry excerpts `geometry.rs` SHA256 `d3ad5c9340963fba4b3101283bb5e749ed30ab3f8544a8bd3562c23a8408e9e2`.

Remaining integration: combined Rust typecheck, actual cold/warm original GLB cache hit/miss/CPU trace and actual slow-walk imagery/p95 gate. The source-byte identity in any enabled original optical-motion recipe must be reconciled by the owning integration package after this exact review, not silently waived. This package does not change atomic LOD scene/contact publication, physics or camera/input gates; actual slow-walk control/flicker remain separate verified blockers.

## 01.01.2027 tail-latency follow-up: persistent exact source exposure (a792c946)

Actual bounded Medium walk trace 42d5: frame 870 115.695 ms (PostUpdate
108.186 ms, game_object_frost_sync 97.521 ms); frame 1009 106.803 ms
(PostUpdate 99.222 ms, game_object_frost_sync 88.659 ms). Marks revision 0,
approximately 495–500 caps / 386k–438k cap vertices, no building reads/roofs.
These are measured object-frost tails, not yet proven cap-only attribution.
The preceding per-sync cache section was the initial implementation; it is now
extended across sync calls. Registry: 44 historical model families + 2 E290,
3 LODs each, i.e. at most 138 nominal original asset paths. The actual
same-source geometry and exact relative transforms still determine reuse;
there is no assumed hit rate. Stable existing caps do not rerun derivation.

The persistent LRU retains only unscaled original `extract` + `exposed_faces`
results using the previous full ordered source key. **New exact source input
witness** compares the current original Mesh before every hit: triangle
primitive topology, `Float32x3` position element bits (including signed zero),
and complete index representation (`None`, U16, U32). A missing or unsupported
position/topology contributes no extraction faces. A same-handle in-place edit
therefore invalidates immediately, regardless of delayed Bevy AssetEvent
publication. Neither unused normal/UV/color attributes nor material enter the
extraction witness. Source ancestry, actual pose, ID, visibility, node/vertex/
index bounds and mesh validity are still verified before the cache read; no
hash-only acceptance, no root/LOD/scale quantization, no stale heat/mark reads.
Fresh per-instance face ranking, exact allowance/topology, cap generation,
mark refinement, animation, contact, and ownership unchanged. No old cap is
kept against a mismatching active scene when LOD changes. Existing resident
caps continue during ordinary mark/work deferrals by the original rules.

The retained row limits are 64 entries (LRU), 240,000 face-vector capacity
(~13.44 MB at 56 B/face+depth), 4,096 primitive-key capacity, and 4,000,000
conservative 32-bit original source words (16 MB; boxed exact position/index
payloads, u16 indices charged as u32). Thus <30 MB payload plus bounded
key/snapshot/HashMap overhead. A single oversize source runs the original
uncached derivation, no geometry truncation. Misses may copy original source
and must still derive; valid hits are O(source positions + indices) exact
comparisons, avoiding transformed-vertex vectors, triangle cross products,
local ceiling hash map construction and source filtering. No hit cost/FPS
claim without actual same-build trace. Entire cache cleared with normal
presentation/authority clear; per-sync hit/miss/bypass counters reset only.

**Actual direct cached Mesh CPU regressions: 2/2 PASS, Exit0.** Exact same
production cache and unchanged geometry functions, three scales and full
Bevy render position/normal/UV0/tangent/RGBA/indices equality. Explicit
cross-frame tests with actual Bevy Assets<Mesh>: real hits across sync calls;
same-handle position mutation without event delivery triggers miss and exact
fresh geometry, unrelated normal mutation remains hit; index order change,
U16→U32→implicit, removal of positions invalidate correctly; repeated
unchanged inputs reuse, LRU evicts oldest row and capacity bounds hold;
source over face cap bypasses without quality reduction. Separate metadata
check PASS; Rustfmt parser (no formatting churn) and Git diff check PASS.
Source geometry excerpts unchanged from 6433a312. Local direct proof
`lc-cap-persistent-proof-20270101/proof.txt` SHA256
`335319ba67b66223568856e68a772bc07318319d30c745ccc0236c15c11b09cb`, exact
isolated `probe.rs` SHA256
`17a04708dad45eb7d058061bb66a773a20cd4d9750c14925dcfbe81417b575ca`.
No shared Cargo, native or GPU run. Synthetic real Mesh data, not a loaded
production GLB. The integrated ECS derive/call path and optical source-byte
recipe still require central revalidation; never silently waive its source pin.

Trace-only (non-shipping `perf-chrome-trace`) spans distinguish
`forest_vegetation_cap_sync`, `_sources`, `_derive`, `_source_exposure`,
`_instance_surface`, and `forest_vegetation_icicle_sync`, `_sources`,
`_ready_source`, `_publish`. Existing icicle hierarchy/readiness and publication
logic unmodified. Next proof must attribute tails on the same actual native
walk and record actual cache stats; no claim that cap derivation caused the
previous full 97.521 ms object-frost interval or no visual regression.
