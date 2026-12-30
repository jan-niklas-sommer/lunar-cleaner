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
