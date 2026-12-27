# E119: bounded, presentation-only entity reuse

Base: `5188686`. No new dependencies, no changed models, audio, authoritative rules, confirmed actions, terrain, collision, economy or network state. The original effect geometry, fades, animation, and material selections stay as they were.

## Candidate inventory / chosen approach

- `fx/ice.rs`: existing cosmetic wet/mist/shard meshes already share cached mesh/material handles but allocate/despawn ECS entities on every sample. Reuse up to the already-existing 180 effect budget, created lazily; no new startup allocation. The payload is removed and visibility hidden at expiry.
- `projectiles.rs`: exclusively the cosmetic display and impact entities. Existing unbounded active display behavior is preserved; at most 64 **idle** slots per family are retained. Excess expired entities are despawned as before. No change outside rendering system registration and the presentation section. The ordinary render interpolation and material/fade formulas are unchanged.
- `fx/tools.rs`: already uses persistent player-indexed spark/pulse slots, so no duplicate pool.
- The separate E227 volume-layer visual path and audio pools are outside this reservation. No broad effect count limits added to those.

On acquisition the complete display bundle is replaced (including active owner/lifetime payload, absolute position, local transform, mesh, material, and visibility). On retirement the payload disappears and visibility becomes Hidden. The scratch free list is rebuilt from the actual query every update rather than retaining stale entity IDs across game exit. Snapshot replacement cannot reuse the previous visual history; even an intervening render before the next fixed update discards wrong-epoch particles or impact cues. Scene-owned entities retain the existing `DespawnOnExit(GameState::Playing)`.

## Reproducible CPU checks

`cargo test e119_ -- --nocapture`

- Actual Bevy World and scheduled command application using render-component bundles, headless: each of 128 bursts activates 32 visual entities. The old allocate/despawn path is the explicit comparison. The test verifies unique entity allocation IDs, payload/transform/material overwrite and no visible idle entity at every burst. Exact expected allocations are 4096 old, 3588 with four idle slots, 32 with 64 idle slots; actual counts and elapsed schedule-only CPU microseconds are printed. This is a controlled ECS allocation/churn comparison, **not** a GPU frame-time benchmark or a simulation/weapon test.
- Real existing ice particle producer/animation schedule receives ordinary confirmed generic ice events across fresh terrain; cap 1 and cap 180 must produce identical encoded authoritative ice. It also checks actual slot reuse, hidden expiry, and a snapshot epoch change between presentation updates.
- No visual pool is read by simulation. For the ticket's broader duration-load acceptance, the main integration must verify the combined build and native rendering and use the existing confirmed-work/volume results; these headless checks alone do not claim new GPU/native or sound acceptance.

## Acceptance

Feature code and regressions delivered; measured results and actual integrated native observation pending central run. No full benchmark, audio test, production E227 change, or personal approval claim by this branch.
