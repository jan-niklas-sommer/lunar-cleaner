# E251/E252/E254 — native development visual integration

**Source only.** No compile, GPU run, screenshot, visual/performance test or game launch was executed for this integration. The previous material, lighting and water module evidence is not evidence of this new native binding.

## Explicit opt-in

`FOREST_VISUAL_PROFILE=low|balanced|high` chooses the existing Cozy rig and water profile for the native globe entry. `FOREST_VISUAL_MOOD=clear-ice-day|apricot-evening|snow-front|polar-night` optionally chooses one static resolved light mood (default clear-ice-day), and `FOREST_VISUAL_REDUCED_MOTION=0|1` controls water motion. Without the profile, normal lighting/water and old proof routes retain their defaults. Explicit profile + historical proof routes is rejected. This is a development option, not a released graphics menu.

- One actual GlobalCamera is configured once (HDR, AgX, chosen cascades/MSAA/Bloom/fog); High SSAO remains OFF because actual device and TAA/rebase capability are unverified. The current guest camera activity gate and transform remain unchanged. No second camera, clock or sky. One existing light is created from the static body-space rig, plus existing ambient/clear resources. After movement and rebase the very same light is updated using the stored body direction.
- One opt-in GlobalWaterPlugin uses the existing stream water mesh, shared optical material and mapped quality. The rig's linear horizon colour and a deliberately darker static zenith gradient provide fallback sky colours, not a real environment probe, reflection buffer, SSR or weather simulation.
- Existing GlobeMaterials resource owns MeltWetness. Legacy native foot path and actual scene-aware Solo session provide only newly accepted positive ground receipts paired with their real BeforeTiles. Up to 64 actual touched tiles per receipt, the unchanged canonical face/x/y and actual Mixed/Clear state; partial frost, misses, object thaw and repeat receipts never invent wet cells. Startup clears presentation cache; session role/world/guest binding changes, disconnection/rollback and authority/display fault clear it as well. Rebases do not clear.
- Host accepted deltas and guest replica snapshots do not currently expose the matched host BeforeTiles to this entry. No remote wetness is guessed. Vehicle impact owner does have the paired witness synchronously in fleet/houses.rs::ground, but an explicit owner-aware resource hookup is still needed; cached last_vehicle_witness is never replayed. Crystal/frost/heat emissive effects need their separate genuine global shader/light binding and native proof.

## Deferred joint acceptance

Typecheck the actual native example and old proof/fixture examples, verify normal/historical defaults, then real profile captures at day/evening/night/snow/front and after rebase. Inspect the same camera/light count, fog/shadow/HDR/Bloom, opaque fresh snow until fully cleared, paired wet cell drying and no fresh wetness on misses/objects/rejoin; test real water shoreline, reduced motion and LOD without ghost layers. Measure Low/Balanced/High on target hardware; no SSR/SSAO/performance/visual quality claims until actual native results. Host/fleet wetness and dynamic sky/time/lighting remain explicitly open.

Statische QA: legacy visual notice_delta Fehler setzt fatal und leert auch den bisherigen Nässeatlas, wie der Session-Pfad. Keine Kompilierung.
