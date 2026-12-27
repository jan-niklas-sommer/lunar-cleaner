# E184 - Interactive Glutchen guide and loading illustrations

An opt-in Studio module and example. Nothing registers itself in `main.rs` or writes gameplay state, preferences, network records, or progress. E120 owns active localization and E121 the actual input mappings. The native example uses Bevy/Lunex with the existing E149 mascot atlas, E146/E147 equipment/navigation artwork, and actual E168 `forest_clearing` nature assets in its illustrative test background. The background is **not** a new planet, save, or gameplay world. Three authored vector loading illustrations use the same cool/warm visual vocabulary; see [asset notes](../../../assets/studio/e184/README.md).

## State and adapter handover

- `model::Delivered` accepts only confirmed host/solo snapshots: `role`, `connected`, `has_used_breath`, `first_payout_received`, `first_tool_purchased`, optional real `loading` phase, existing `hints`, separate `heater_companion` preference and reduced motion. Do not infer the economy values from a timer, balance, screenshot or attempted action. The core owns their meaning and the current snapshot lifecycle. A guest receives the real shared milestones and connection flags; late join must not reset previously completed work.
- `native_hint_active` hides the Studio helper if an equivalent product HUD hint or tutorial is active. The guide is an optional surface, not a second tutorial authority. Existing E149 companion placement should either show this mounted guide or existing hint presentation (never add a duplicate mascot for the same event). When actual loading starts, supply `Loading::{Terrain,Assets,HostSnapshot}`; when the actual loading completes, supply `None`. The view has no fabricated percent, progress timer, minimum duration, wait button, or own loading state. The visible loading illustration may change only on delivered phase changes.
- `Guide::from_snapshot(snapshot, skipped)` consumes a host-controlled snapshot and initial local skip preference. `GuideView::new(guide, language)` validates E170 catalog plus the `onboarding.guide.*` supplementary labels (no overlapping keys). Add `GuideViewPlugin` only in the desired lifecycle, with one `UiLunexPlugins` registration. The example creates the camera and assets, including a real native E168 nature group; the product should mount under its own camera and existing HUD lifecycle. Dispose `GuideRoot` and stop the opt-in systems when leaving the intended view; the installed example plugin is intentionally standalone.
- Call `GuideView::deliver` before rendering when the authoritative state changes, or `set_language` on a real locale change. `Presentation::Hint(Breath/Payout/Purchase/CoopHost/CoopGuest)`, `Complete`, `Resume`, `Hidden`, and `Loading` express presentation only. Confirming a coop welcome acknowledges only that introduction; skipping hides the local helper; repeat resumes at the currently relevant authoritative milestone (not the first step of an already advanced world). Resetting the guide never resets progress. Expose `guide().skipped()` to E120's real preferences adapter if persistent skip is desired; this module writes nothing.
- The guide root, every noninteractive decorator and even the loading art use `Pickable::IGNORE`. Only its own real native UI buttons accept input. No pause, player disable, gameplay action interception, tap-to-progress or focus steal. The real input owner can route actions according to existing product behavior. The proof uses direct Bevy keyboard events, not a physical controller or online session. While a real supplied loading phase is active, only the illustration is shown; the view cannot create or extend the underlying loading phase.
- `GuideAssets` uses the real E149 80-frame 5-bank atlas (no copy) and native 12 fps animation, independent of progression. `reduce_motion` selects the exact first frame of the bank. Mascot art/animation is omitted when the supplied independent E149 `mascot_enabled` preference is off; the `guide_enabled` flag corresponds to existing hints preference and does not change the separate mascot setting. Real loading art still carries useful text. No sounds added: this UI only displays supplied state and does not add a competing cue over existing E148/E149 product effects.

## Examples / reproduction

```powershell
$env:CARGO_TARGET_DIR='C:\dev\eisplanet-graphics-target'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo rustc --locked --offline --example studio_e184 -j4 -- --cfg eisplanet_e184_audit
$exe = "$env:CARGO_TARGET_DIR\debug\examples\studio_e184.exe"
& $exe --self-test
rustc --edition 2024 --test src/studio/onboarding/model.rs -o "$env:TEMP\e184-model-tests.exe"
& "$env:TEMP\e184-model-tests.exe"
# Interactive fixture (DE or EN; not a save/load or gameplay test):
& $exe de
# Native QA, actual Windows window and physical screenshot size, separate fresh destination:
$sha = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
python -B tools/studio/onboarding/native_review.py run --exe $exe --sha $sha --repo (Get-Location).Path --out 'C:\dev\eisplanet-e184-native-repro' --sizes 720 uw
```

In the interactive fixture `1` = untouched first player, `2` = breath used, `3` = first payout, `4` = first purchase already completed, `5` = late connected guest, `6/7/8` = delivered Terrain/Assets/HostSnapshot loading state. `W` moves the native example camera while guide is present and not during a supplied loading phase; the controls are demonstration fixture actions, not production key bindings or simulated real money. Use native UI buttons or Tab/Enter to skip, repeat or acknowledge the guest introduction. The review route drives tested controls with native focused button/Enter events rather than calling their state handler directly. Input and state changes are logged.

`native_review.py` requires Python/Pillow. It validates immutable executable SHA256, Vulkan adapter, actual 1280x720 or 2520x1080 native screenshots, loaded source nature, state markers, shapes/text/control geometry, expected native actions and movement, loading exit, no asset failures and all expected files. It also provides `pack --native <successful native run folder> --out <new evidence directory>`. The example sets logical 853x480 / 1680x720 windows for the tested Windows 150% display scaling; on different systems intentionally adjust fixture dimensions and report actual pixel size. DEV/GPU hardware leases must be coordinated before running.

## Native R2 proof and corrective iteration

Built on `9437a91`. Final immutable R2 EXE SHA-256 `d361861f507f3578d168ceb421bb1f84c28082b1dbd1225f53e35b3749000d0c`. Offline locked optimized DEV build succeeded in 8.59 s, CPU self-test passed. The six [model tests](native/model-tests.txt) passed, as did [two-language executable self-test](native/self-test.txt) and [byte-exact SVG/PNG regeneration](native/svg-check.txt). The 30 supplemental keys are disjoint from E170, and all 111 existing E168 scene roots reported ready before every capture.

Actual Vulkan/RTX 5080, 4 distinct runs (DE/EN at 1280x720 and DE/EN 2520x1080), **60 native PNG screenshots total**, 15 state checks per run, all `errors=0` and exit 0. Every run exercised three real focused Bevy button Enter press/release activations (skip/repeat/acknowledge), one native keyboard W camera move with guidance visible, seven distinct native E149 animation frame indices, reduced-motion bank-frame zero, and separate companion-disable without suppressing the guide text. The delivery at frame 680 removed the actual loading surface in the same frame and restored the guide's one control (`E184 LOAD CLEARED native same_frame=true`); no minimum display duration or fake progress. Geometry measured actual text shape/rectangle, control caption bounds, full shell/viewport and expected button count, not a mock estimate. This proves native example UI interaction, **not** an end-to-end live planet, a real online guest or a physical hardware-controller/OS mouse certification. No new audio cue is part of this ticket.

| State | German 720p | English 720p |
|---|---|---|
| Terrain loading | [DE](native/720-de-00-loading-terrain.jpg) | [EN](native/720-en-00-loading-terrain.jpg) |
| New player | [DE](native/720-de-01-new-player.jpg) | [EN](native/720-en-01-new-player.jpg) |
| Movement with guide visible | [DE](native/720-de-02-movement.jpg) | [EN](native/720-en-02-movement.jpg) |
| Skip | [DE](native/720-de-03-skipped.jpg) | [EN](native/720-en-03-skipped.jpg) |
| Repeat actual step | [DE](native/720-de-04-repeated.jpg) | [EN](native/720-en-04-repeated.jpg) |
| First payout pending | [DE](native/720-de-05-payout.jpg) | [EN](native/720-en-05-payout.jpg) |
| First payout confirmed / shop | [DE](native/720-de-06-purchase.jpg) | [EN](native/720-en-06-purchase.jpg) |
| Purchase confirmed | [DE](native/720-de-07-purchased.jpg) | [EN](native/720-en-07-purchased.jpg) |
| Late guest, completed milestones retained | [DE](native/720-de-08-late-guest.jpg) | [EN](native/720-en-08-late-guest.jpg) |
| Guest acknowledged | [DE](native/720-de-09-guest-ack.jpg) | [EN](native/720-en-09-guest-ack.jpg) |
| Duplicate native tutorial suppressed | [DE](native/720-de-10-native-hint-hidden.jpg) | [EN](native/720-en-10-native-hint-hidden.jpg) |
| Equipment loading | [DE](native/720-de-11-loading-assets.jpg) | [EN](native/720-en-11-loading-assets.jpg) |
| Host loading | [DE](native/720-de-12-loading-host.jpg) | [EN](native/720-en-12-loading-host.jpg) |
| Loading ended | [DE](native/720-de-13-loading-ended.jpg) | [EN](native/720-en-13-loading-ended.jpg) |
| Mascot disabled independently | [DE](native/720-de-14-mascot-disabled.jpg) | [EN](native/720-en-14-mascot-disabled.jpg) |

Wide visual samples: [DE terrain](native/uw-de-00-loading-terrain.jpg), [EN new player](native/uw-en-01-new-player.jpg), [DE late guest](native/uw-de-08-late-guest.jpg), [EN host loading](native/uw-en-12-loading-host.jpg), [EN loading ended](native/uw-en-13-loading-ended.jpg). These selected UW JPEGs are downsampled to 1260px for review; the 2520x1080 originals, per-stage rendered pixel sizes and hashes for **all 60 images** are retained in [summary.json](native/summary.json), together with [DE 720 log](native/720-de.log), [EN 720 log](native/720-en.log), [DE UW log](native/uw-de.log), [EN UW log](native/uw-en.log). All source/proof/immutable binary hashes in [build-provenance.json](native/build-provenance.json). JPEG proof pack is not a continuous screen recording.

R1 was not accepted: two long German loading tips failed the true text boundary audit. [Equipment R1](r1-comparison/11-loading-assets.jpg) / [R2](native/720-de-11-loading-assets.jpg), [host R1](r1-comparison/12-loading-host.jpg) / [R2](native/720-de-12-loading-host.jpg). R2 explicitly constrains wrapped text width and uses a column inside the loading tip row, giving readable line breaks with the same visual card and same illustration (no screenshot crop hiding failure). The background of the early R1 review also had an artificial flat-plane edge; [R1](r1-comparison/01-new-player.jpg) / [R2](native/720-de-01-new-player.jpg) intentionally use different composition cameras and surfaces because the revision changed the review landscape. R2 replaces the visible finite plane edge with a continuously shaded height mesh and samples a 16-point support ring for grounded E168 models, without changing any source GLB or product terrain implementation. The horizon is intentionally a simplified test landscape, not the final E226 art direction. R1 failed log and hashes are preserved in [separate comparison folder](r1-comparison/hashes.json), never counted as passing proof. Representative R2 DE/EN and native ultrawide states were visually inspected in addition to geometry checks.
