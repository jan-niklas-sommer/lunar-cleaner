# E247 — fresh Main Base entrance, 2026-12-30

Playtest request: fresh game should begin at the actual Main Base, with the Main Base already thawed. This source candidate implements the entrance, not a gratuitous paid or visual-only thaw.

## Source changes and invariants

- Fresh extended Solo and Host (including Compact/Paged selected roles) and fresh selected HD Sandbox constructors carry a one-shot initial-spawn lease. Existing resume/restore and Guest/reattach constructors never arm it. Explicit native `from_pair` only consumes it if the actual selected original `NormalHomebasePlan` is present, after the existing native owner/selection check. The original seed/layout spawn remains the immutable plan identity. The selected HD Host additionally compares the plan's exact bytes against its typed network selection; Solo Sandbox checks its frozen plan bytes.
- The new body candidate is selected on the exact dry verified access-ground route, 0.65–4m from the original entrance ramp toe, facing the ramp. Existing exact authored support is used as a detached candidate check only, not published as an invisible scene. The body must match the terrain ground, be unblocked, and have valid standing support. No arbitrary world coordinate or roof spawn. Actual full native asset/support/HD readiness gates still govern movement and peer admission. Missing valid entrance fails closed.
- The one real canonical runtime is updated before first interaction; the native camera/stream and observer rebase follows that body once, before normal input. Combined startup may already have rebased it. No foot runtime reset for resumed or guest/reattached worlds. The selected original HD Host retains the existing proof-derived guest spawn, separate from this local entrance body.
- Original Homebase selection/geometry identity, existing saved formats, landscape, FrostSurface, object marks, progress, currency and receipts remain unchanged. The non-HD Compact fallback has no actual Normal Homebase; it is deliberately not relabeled or given a fake model.

## Blocker: the actual original Main Base is not already ice-free

Read the exact staged pinned GLB from the current real bank, `E:/lunar-cleaner-playtests/Frostspuren-5713ae5e/runtime-assets-generator/forest/claude/infrastructure/base/models/homebase_lod0.glb`; inspected its JSON chunk. This is the same 13,021,196B source as `HEAD:art/claude-cozy/infrastructure/base/models/homebase_lod0.glb`, SHA256 `91b5303690e73e84b2cb372c84f8eaa185d74f7e9d6308d70e3866147db35d0c`. The actual baked asset has these authored material assignments:

| Mesh / primitive | Material | Vertices |
| --- | --- | ---: |
| 0 `Art / Ground` / 39 | Snow | 1,279 |
| 7 `Art / Dach` / 7 | Ice | 3,300 |
| 7 `Art / Dach` / 8 | Snow | 1,712 |

These are within the original structural mesh inventory counted by the existing native verified source/collision seal. The Snow material also appears in four smoke meshes and Ice in decorative indoor globes; global material replacement would be incorrect. The alternate `art/infrastructure/base/models/homebase_lod0.glb` (1,802,624B; 278 meshes; SHA256 `200844f50d9100665df4783d97bbe3ae91931833b99aff30b088841bbe444ae3`) is a different historical model, not an approved dry variant of this original. Retain the current original geometry and physical collision, rather than hiding structural primitives or swapping the approved art.

Request an original dry Claude variant with separately verified former snow/ice surfaces and intact underlying opaque roof, walkable ground, deck/stairs/doors, updated source/collision manifest and explicitly versioned/profile-bound selection. Keep the indoor globes and smoke. Native weather can remain independent; do not generate paid receipts for the building's authored initial condition. Any broader already-thawed terrain yard needs a separate explicit canonical baseline design: existing save/coop checks require `economy.area()` = actual `FrostSurface.thawed_area_m2()`, fresh Host requires both zero area and no stored tiles, and earnings are derived from that ledger. A separately typed/persisted/replicated baseline must distinguish preexisting clear ground from player heat, not pre-credit the wallet, falsify progress, or suppress the visual mask locally. No new baseline is introduced here.

## Proof and remaining gates

Static Rust parsing of both changed files and `git diff --check` passed. No Cargo build, native launch or audio/GPU process was started in this isolated worktree while other teams compile. Existing independent E289 NormalHomebase placement regression may still block entry. No runtime pass or E247 closure is claimed. Verify selected fresh Solo, Host and Compact/Paged roles with original asset bank, actual body/observer and camera at entrance; verify original door, roof and physical support, actual no-paid or no-progress side effects, Save/Load preserving previous canonical history, and Guest joining/rejoining through existing proof. Repeat with the approved thawed actual asset once supplied, obtaining visible and physical evidence. Compact ordinary fallback must remain labeled honestly.
