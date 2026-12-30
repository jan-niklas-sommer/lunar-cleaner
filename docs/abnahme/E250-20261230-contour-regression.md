# E250/E247 contour regression — 30 December 2026

Status: reproduced failure, investigation and diagnostics; exact native gate remains open.

* Reported live warning: previous original triangles `[276,214,215,216]`, candidate `[214,215,216]`, deferred 2.
* Independent E339 native proof reported fatal snow rendering in `ChunkId(353)`: previous `[648,649,650]`, candidate `[650,584]`, deferred 3. Neither log establishes which deferral reason occurred.
* Scope: source inspection and targeted regression only in this worktree; no build or native proof was run by this worker while the other compiler lane is occupied.

## Mechanism and constraints

The candidate builder prioritizes prior original triangle IDs, but `GlobalFrostShell` still applies finite canonical-cell and output-mesh budgets. An exact callback may return `NeedRefinedNeighbor` (the thaw/round shoulder reaches a protected coarse outer edge) or `WorkLimit` (bounded search, regions, operations or mesh generation); a completed exact mesh may exceed the chunk output cap. These are not equivalent to a failed authority update. The original aggregation only counted them together. Diagnostic counters now distinguish these cases, while the existing `refinement_budget_exhausted` flag distinguishes exhaustion before callback execution.

Do not treat `prove_clear` as proof that the fine displayed contour is empty: `preview_round_contour::Shoulder::at` integrates spatial deposits, and rounded shoulders can span neighbouring canonical cells. Nor may a failed exact attempt be silently relabelled exact. The new focused regression verifies that even a successful canonical coarse-clear proof does not classify deferred triangles as exact-refined.

## Recovery design (central integration)

1. Retain the complete prior resident on rejected candidates, including the same geometry/layout/revision identity. Do not display a partial candidate, clear the affected chunk, declare it ready, or advance displayed progress on behalf of the renderer.
2. Keep the candidate pending/stale and avoid an unbounded same-generation retry cycle. A new valid activation key, available matching neighbour, or explicit bounded remediation budget can permit a new attempt; permanent failure should remain visible to the user/QA rather than fatal-exiting or reporting success.
3. If the diagnostic demonstrates `NeedRefinedNeighbor`, stage both sides of the actual shared edge at the same authority revision and compatible topology; only then relax the shared-edge preserve flags and activate them atomically after seam validation. Do not relax external or unmatched edges. If the diagnostic demonstrates budget/mesh exhaustion, use a bounded staged exact rebuild or reuse unchanged exact fragments with an explicit same-generation dirtiness proof, and validate the aggregate limits. Prioritization alone is not a solution to an impossible budget.
4. Preserve frost, economy and save/network authority; no new thaw is credited as recovery and no canonical frost is cleared to make a mesh fit.

## Focused and native verification to perform

* `cargo test --lib deferred_exact_triangles_are_not_reported_as_refined_even_after_clear_proof` and `cargo test --lib exact_refinement_touching_coarse_edge_defers_until_neighbor_is_ready`, followed by the existing fine contour/chunk-seam tests.
* Replay the exact E339 proof generating `ChunkId(353)` with its pinned source commit, same world seed/target/actions and a captured start-to-exit native log. Record prior/candidate IDs, individual deferral counts, exhausted flag, actual pending/ready state, mesh activation and seam evidence. Confirm no fatal exit, no loss of authoritative thaw, successful bounded convergence, no visible re-freeze/cracks, and no new authority increments for already cleared areas.
* Repeat the manual chunk sequence with the original reproducible action stream where available. Do not close E247/E250 solely on a source check or lack of process crash: deferred pending state without eventual exact convergence remains a failing visual gate.

## 23:04 CET corrective candidate (still unverified)

Claude's pinned E339 handoff `36ae36d0` documents the deterministic
`ChunkId(352)` reproduction with the new individual counters:
previous `[700,701,702]`, candidate `[700,701]`, neighbor 0, work 3,
mesh 0, budget exhausted true, four 1 m² heat actions. Its later
local increased-budget attempt (`20261230-225340295-out.log` in the
E339 playtest output) still failed: 16 prior IDs, candidate missing 820/821,
neighbor 0, work 5, mesh 1, chunk budget not exhausted. Thus increasing
one global cap is not the corrective design.

Source package in the Core candidate:

- Progressive exact candidate cache keyed by the original Earth triangle
  IDs rather than aim-priority ordering. Each entry checks the same three
  source vertices, model parameters and edge policy, canonical corner depths
  and exact immutable tile values over the entire shoulder search (including
  other cube charts). No digest collision, approximate tile classification,
  historical lifetime list or continuation of a foreign world.
- Cache hits preserve the original exact coverage witness, do not consume
  the expensive fresh generation budget and are separately reported.
  This permits a bounded multi-pass reconstruction without restarting every
  already finished triangle every frame. Stamps are conservative whole-tile
  witnesses; unrelated changes outside its tile set keep an entry valid,
  any changed tile invalidates it. The original 262,144 fresh cells per chunk
  pass and 65,536 per triangle remain fixed. Cache admission tracks actual
  cloned vertex/index vector capacity, no more than existing aggregate
  262,144/1,572,864 limits; tile witness payload/capacity <= 8 MiB with at most
  8,192 metadata entries. Lower-priority candidate cache entries may be
  evicted for published-priority ones. Transient cache is not canonical Frost.
- Bit-exact complete vertex interning within each exact triangle eliminates
  repeated fan vertices without positional quantization, normal smoothing,
  triangle loss or material changes. Index/vertex hard limits remain.
- The previous arbitrary 512 lower-region ceiling and exhaustive per-leaf
  region scans are replaced by local 16-canonical-cell bin indexing across
  all cube charts. The bin query is a conservative spherical cap projection;
  the former exact region-distance narrow predicate is unchanged. Canonical
  partial/clear rectangles already belong to a lower region. Lower rectangle
  count and bin memberships are bounded by scanned cells, narrow query
  work remains capped at 2,000,000 actual row/bin/region visits. This allows
  larger legitimate contours without automatically spending the old full
  region set for every leaf.
- New diagnostic `deferred_complexity_refinements` distinguishes intrinsic
  per-triangle hard limits from pass budget/query deferral. No failed,
  unresolved, stale or coarse-clear result counts as exact. The central
  pending path must ensure bounded retries and keep the last complete
  resident until all already-published exact IDs can be recovered. The
  remaining hard aggregate geometry cap or an actual intrinsic complexity
  cap can still block convergence at pathological density; neither may be
  ignored or reported as abnahmebereit.

Four new focused regression tests: progressive two-triangle recovery
(across a deliberately insufficient single-pass budget, stable final mesh),
stable original-index cache and real local versus remote canonical changes,
spatial index compared to the prior brute-force predicate at cube seams with
>512 regions, and bit-exact attribute-aware vertex interning. The original
deferred-exact test now distinguishes all counters including intrinsic
complexity.

Actual verification by this worker: Rust parser via rustfmt and git diff
whitespace checks only; compiler lane is coordinated by the parent.
No CPU test execution or native success claimed here. Required next checks:
all `global_frost_render` CPU tests plus exact E339 proof replay, including
the stronger late trial and actual normal game action stream; record
bounded recovery, eventual readiness, exact retained IDs and no visible
contour regression. E247/E339/E250 remain open.

## 23:32 CET follow-up: actual visual defect, no acceptance

Reviewed native d99a9e1d proof PNGs `2-aufgetaut-hingesehen-leer.png` and
`3-nach-echtem-auftauen.png` under proof-20261230-232425558. Dog lifecycle
proof succeeded, but the snow shows large straight triangles and slits, not
the intended local opaque curved/sinking shoulder. This is a separate
visual failure despite a process that no longer fatal-exited.

The previous native candidate guard checked only for loss of *already
published* exact IDs. Newly selected triangles which deferred because of
work, intrinsic complexity, unknown local selection or the output cap were
therefore allowed to publish as coarse interpolants/wedges. This can
expose or distort an entire coarse triangle. Also, only chunk outer edges
were explicitly preserved; an exact triangle adjoining a newly
uncertified or still-coarse interior member could use the curved exact
edge against that member's coarse chord. The original proof log did not
record selected/deferred IDs at each candidate acceptance, so the precise
triangle(s) in the screenshot are not yet proven. Both source holes are
corrected in this package:

- A strict cached candidate preselects the whole actual Earth request.
  Every selected or not-yet-certified-pristine triangle counts as
  required, independent of previously published IDs. Coarse certification
  with a contradictory actual non-full corner is explicitly unknown.
  Actual indexed interior adjacency requires the original shared chord
  against a certified-pristine coarse member; exact/unknown pairs do not
  pretend the partner was published.
- A conservative positive tile query now inspects only actual overlapping
  canonical tile bytes within the shared local work budget. A nearby mixed
  tile with no lower cell in the shoulder does not demand irrelevant exact
  geometry. Unknown/exhausted selection remains explicit, not pristine.
- `exact_candidate_complete()` requires all exact requests admitted. Any
  unknown, neighbor, work, complexity or mesh defer makes it false.
  `to_bevy_mesh` refuses incomplete strict candidates. Even the internal
  incomplete candidate mesh avoids exposing a coarse wedge/slant and
  retains full opaque fallback for its rejected member; that mesh is
  diagnostic only, never native current. Native callers must retain the
  last complete resident, keep pending, and withhold staged permission.
- Exact clipped geometry, canonical frost, radius, economy and shoulder
  remain unchanged. Actual outer chunk edge crossings still require a
  compatible matching neighbor transaction (no arbitrary chord
  relaxation). A genuine unresolved pair remains an open gate.

New focused tests: a non-full corner in a strict newly deferred (or
contradictorily announced pristine) request cannot yield a Bevy mesh;
interior paired/coarse edge preservation; actual fine-disc heat crossing
two adjacent coarse triangles converges with exact center clear and
distant probes opaque. Existing progressive-cache test additionally
requires non-publishable first pass and publishable complete second pass.
Only Rust parser/diff checks executed by this worker; actual CPU/native
replay and visual acceptance still required.
