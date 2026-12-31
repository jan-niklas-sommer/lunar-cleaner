# E353 — independent optical lease audit and baseline lighting continuity

## Observed source and actual prior logs

Baseline `35c2748c`, active source `d8b27b19`. The existing two matched
`road-walk-35c2748c-medium-{0,1}-...` launch JSON use the same EXE SHA
`b606ecb0...`, stage SHA `2d0e6b0b...`, road-async modes 0/1. Neither
recorded selected flag set has any outdoor-IBL, cloud-shade, cabin-fill,
SSAO or graphics-profile candidate. Mode 1 expired with zero certified walk
frames, not a completed performance comparison. No optional-effect lease
is proven active by these logs.

The baseline actual painted sky is nonetheless installed whenever its
staged original E169/E235 sources exist (`forest_session_sky.rs::install`,
not restricted to `FOREST_WEATHER`). Previously `weather_tick` in
`forest_session_visuals.rs` treated near history/snow/scene/view readiness
loss exactly like a real world/menu/fault exit: `no_weather` cleared the
sky enabled flag, adjusted rig and weather presenter smoothing. The
separate center-mismatch branch also cleared sky and adjusted rig. The
central `apply_native_visual_rig` instantly substituted the static base
`profile.rig` on that dropout, changing actual key lux, ambient, clear,
fog and water horizon. `StudioSkyPlugin::update_background` hid the one
actual sky entity then reinserted its cached material when visible again.
This is a concrete independent source-level optical discontinuity in the
ordinary product even without optional graphics features or the separate
book-camera layer mask. No claim that every observed stutter is from this.

## Exact scoped source correction

`forest_session_visuals.rs` now separates `display_rig()` from `rig()`
(current strict local scene read) and `current_weather()` (actual weather
HUD/roof/particle/audio consumer). The central key/ambient/sky owner must
apply `display_rig()` (one-line coordinated central-owner change); actual
settings application in this file also reads the display rig.

- Hard lifecycle/owner/menu/map/loading/garage/shop/fault losses, foreign
  world/profile, invalid authenticated guest binding, absent/foreign
  confirmed clock/FrostSurface, invalid actual perspective camera or
  nonfinite body/transform, foreign canonical weather sample or presenter
  failure immediately clear both optical and scene reads. Actual owner
  generation/world/binding changes reset the existing weather/sky presenter.
- Complete current scene uses its accepted confirmed foot/seat observer
  exactly as before; additionally requires stream/frame and actual selected
  normal object/foot scene proofs. Ordinary near-readiness/view/pose gaps
  use only the genuine active native camera's current LocalFrame body
  position. `ForestWeatherField::sample_at` independently checks the exact
  actual profile/time/FrostSurface plus immutable terrain/layout and samples
  the real confirmed field. The SAME weather presenter and existing native
  sky projection use that current body and actual time, no stale cached
  light pose, fake clock, or alternate sky/renderer. Its existing unknown
  shelter optical fallback is zero, with continuous presenter smoothing.
- In render-only mode the current `adjusted` scene rig, `weather_frame` and
  `wind` are absent, zero roof/fleet shelter read is attempted, no precip,
  visor, decorative weather, audio/heat/contact/collision/progress authority
  is published. Only the displayed actual key/ambient/sky/fog continuation
  is available. Controller/scene admission predicates remain separate.
  There is no retention of stale images or real contact state.
- Opt-in `FOREST_OPTICAL_LEASE_TRACE=1` reports transitions only:
  `E353_OPTICAL_MODE Off/Scene/DisplayOnly`, reason, whether actual current
  weather is present, and display key/fill/fog tuple. No normal per-frame
  log. Existing valid output remains the same field/presenter/key algorithm.

## Optional leases (not recorded active in matched walk)

| Owner | Current transient work | Independent safe mitigation if actually enabled |
|---|---|---|
| `forest_session_outdoor_ibl.rs::release/maps/synchronize` | removes exact camera env/ambient pair, returns 16% share to global ambient, re-adds pair on valid scene; image maps retained | keep inert maps, bounded consecutive-valid admission, immediate invalidation on wrong actual source/camera |
| `forest_session_cloud_shade.rs::hide/synchronize` | relinquishes/re-adds sun layer; unconditional visibility/transform inserts even unchanged; shadow work can churn | idempotent writes, cached hidden proxy, current-only sun lease and bounded re-admission |
| `forest_session_cabin_fill.rs::clear/synchronize` | despawns exact probe/removes 12KiB image whenever room proof missing; recreates with gain=0 | keep bounded inert exact-key image, revoke actual volume immediately, no stale room/geometry |
| `forest_session_ssao.rs::remove/sync` | full camera configuration and TAA/prepasses removed/reinstalled, temporal history reset | immediate scene/identity cut reset, bounded consecutive-valid admission; no unverified persistent effect |
| `forest_session_terrain_fade.rs::synchronize` | current canonical scene/request/frost failure retires transitional geometry | do NOT keep stale visual pair/contact authority; preserve existing strict canonical retirement |

Do not treat these candidates as baseline cause nor blanket-disable quality.
Optional source changes require separately reserved paths and evidence of
actual installation/churn. Root owns camera/book, road and tree-cap fixes.

## Proof and remaining gates

Source-extracted `OpticalObserver` and exact `LocalFrame` methods with cached
Bevy Math/Transform 0.20.1: 1/1 test PASS, established normal scene selects
actual confirmed observer, missing/mismatched pose or pending scene selects
real rendered body while expressly `scene=false`, exact LocalFrame rebase
round trip, nonfinite camera rejected. Rust source syntax and Git diff check.
Full native/combined compiler/image/performance tests not run here.

Reproduce the exact same walk/turn with opt-in transitions alongside actual
camera layers, terrain/decor readiness and frame timings; compare immediate
before/after image pairs on same world/time/light. Confirm scene proof drops
still withhold actual weather/roof/wind/contact, but same-owner optical
`DisplayOnly` stays continuous (no sky visibility/key/clear-to-base switch).
Hard menu, actual world/guest/rewind/fault exits clear both. Any remaining
frame stalls are separate CPU/GPU bottlenecks requiring measured attribution.

## Compatibility follow-up — selected local V2 HD Solo only

The new continuity path is selected exclusively by the frozen actual V2
terrain recipe, `SessionRole::Solo`, no local split, real `normal_tree_tag`
(HD original-bank route), and actual selected station Solo identity. The
selected path separately requires the exact extended world identity equal
to the station Solo world; no network or other role fallback. Selection does
not depend on fluctuating near scene or camera readiness.

Every non-selected route (legacy/unselected, V1, compact, Host/Guest,
local split or nonstation) executes the original `d8b27b19` `weather_tick`
body, including the original static weather-rig fallback on absence of an
extended/network world identity and all previous scene/Sky/roof behavior.
The only adapter additions there are mirroring its actual `adjusted` rig to
`display_adjusted` for the one central optical consumer, and explicitly
clearing the mirrored display rig on the same old clear paths. There is no
new hard loading/camera/time/normal-scene gate in these unrelated routes.
Explicit selected-owner departure also revokes the prior selected-only
optical branch before any ordinary legacy path can run.

**Actual checks:** automated exact comparison of the non-selected body
against `git show d8b27b19` passed after reversing only the display-rig
mirroring / `no_weather` diagnostic reason adapter and additional Camera
query fields. All 32 combinations of frozen V2/Solo/split/HD/station
selection exercised; only the one actual selected local V2 HD Solo station
combination admits display-only continuation. 2/2 focused actual source
Rust tests PASS (route selection plus original rebased current observer
fallback) with cached Bevy Math/Transform, 0.00s. Full central compiler /
native image pair stays with root; no game build launched here.

## Native 059e93fa ordinary-scene parity correction

Actual Medium V2 road walk logs (private run `road-walk-059e93fa-medium-{0,1}-20270101-000207547570/native-err.log`) showed no `E353_OPTICAL_MODE ... ->Scene` at all, even after the underlying alternating transform-readiness defect was fixed. Sync0: 1,295 frames / 34.040m, zero local-world layer losses, but continuously DisplayOnly after the initial transition. Async1: 1,239 frames / 34.019m, nine inactive local-world frames; three brief DisplayOnly->Off(camera)->DisplayOnly pairs. Weather HUD, wind and optional precipitation must not be suppressed throughout a valid walk.

The original d8b27b19 ordinary weather Update gate is history/snow ready plus the current view centre, followed by the actual confirmed local pose (or actual active Fleet's camera), canonical weather sampler and native presenter. The extra stream chart, object/root and post-propagation foot certificates added to the selected optical path were from a different schedule stage and not historical ordinary weather admission. Remove only those new gates and their unused resource borrows. The selected-only optical path still requires its exact owner, clock, active real perspective camera, finite actual observer and matching confirmed pose within the existing 5cm presenter contract. Missing ordinary readiness/confirmed pose remains DisplayOnly, never a new wind, roof, HUD or precipitation grant. The existing actual original roof coverage readers and subsequent presenter check remain unmodified. Hard transition handling and all nonselected paths are unchanged.

Actual direct Rust proof: 3/3 tests PASS, including original selector/observer tests and exhaustive eight historical history/snow/centre combinations with a real LocalFrame and camera plus missing confirmed-pose denial (0.00s test runtime, actual cached Bevy Math/Transform). Static original source inspection confirms the prior Update admission. No local GPU/Cargo run performed. Native retest must observe true Scene during a valid ordinary walk, and the absence of physical weather publication during actual DisplayOnly gaps; no native success inferred from the source patch alone.