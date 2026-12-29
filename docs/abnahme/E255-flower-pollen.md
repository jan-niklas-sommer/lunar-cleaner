# E255 - Originalblumen: dezente Pollen im aufgetauten Wald

Source-only candidate. No local build/native run. Existing Claude sources are unchanged:

| Original family | LOD0/1 pollen mesh | Material | Vertices / indices |
|---|---|---|---|
| `shrub-flower/plant_flowering` | `Mesh0/Primitive6` | `Material6/std` | 248 / 1440 |
| `shrub-flower/bush_flowering` | `Mesh1/Primitive6` | `Material7/std` | 930 / 5400 |
| `shrub-flower/alpine_flower_carpet` | `Mesh0/Primitive7` | `Material7/std` | 1240 / 7200 |

Read-only original GLB JSON headers establish these primitives, `Art / Laub`, actual `pollen` material with linear RGB (0.67244316, 0.33245154, 0.07227185), opaque texture-free pigment; LOD2 omits it. No original bird/insect asset in tracked library was located, so this change does not invent an animal or population owner.

`examples/support/forest_session_pollen.rs` is mounted as a child of `native_visuals`, with one `FlowerPollen::default()` field in `NativeVisualSession`. `clear_living(world,state)` clears both existing living and pollen ownership at E255 hide/reset/session/stamp loss; `sync(world,seed,decor,frost,caps,marks,input,&current_weather)` runs once in the existing same-frame gated `living_tick` (PostUpdate after actual object/book/transform/visibility readiness, before CheckVisibility). A successful existing living sync and exact `confirmed_world_time().phase_tick == weather.shared.tick` are required; absence hides immediately. Same actual `LivingNatureInput` phase/wind/quality and current weather. No new clock or weather sample. Read existing enabled dynamic `SkyPresentation` and same current phase weather, actual clear exterior cover and daylight. Low/quiet/precipitation/strong wind/unknown off. No static mood fallback.

Ground frost must be clear at actual stable vegetation root and actual original emitter projection. Current published main scene/mesh/material labels/ready instance and source primitive are verified, current paired cap must be hidden in both local and propagated visibility with exact same DecorId, scene and frame. Read one actual indexed original top vertex per source mesh identity (max six cached model-space points); current original point and canonical object frost scalar zero are rechecked every frame. Unknown or still snow-covered means no emission. No fake object mark, contact, collider/pose edits, new layout, new original material, or payout. Current same seed+VegetationId independent phases, coherent existing E255 spatial wind and gentle rising drift, age and distance/density fades. One reused world-space mesh, maximum 24 tiny softly fading amber/ivory glints (576 vertices), no particle entities, new light, extra renderer, or per-particle simulation. Opaque native geometry supplies normal depth occlusion. Current camera and frame are checked; stale render data is immediately hidden.

Native source hookup complete at the exact existing E255 lifetime above (not a second independent display owner or system). Native QA by Core team must demonstrate actual clear flower source, no emission until cap fully melted/propagated hidden, stable near LOD/rebase/day-time gusts, hidden/clear on pause and view loss, no visible discontinuity or excessive prominence, actual render/perf. Source-only test for bounded batch and phase, not yet run. This is a small life cue, not completed E255 wind/animal/footprint scope.
