# E185 - Expedition badge artwork and native art browser

## Scope and original visual design

E163 and E164 were read before work; `git ls-tree origin/main -- assets/ui/svg/badges assets/studio/badge_art src/stats/achievements.rs` showed no existing artwork/table at base `edb98c3`. The seven original motifs and the single E185 art manifest are under [assets/studio/badge_art](../../../assets/studio/badge_art/README.md). Nothing in the actual game registry, progression, achievements, networking, data storage, Cargo dependencies, or E164's production gallery changed. The `art` IDs are reusable visual identities, **not** award IDs.

[Color raster contact sheet](art-contact.jpg) and [grayscale 24/48px state sheet](gray-24-48.jpg) are authoring-time inspections of the original generated raster assets, not native screenshots. The breath cloud and tiny-ice-chip orbital-light contrast remain separate silhouettes at small sizes; the crystal, two suited teammates, industrial convoy, microscope and trophy have deliberately different silhouettes. The state suffixes are not just a tint: lock, dotted clock, check+ribbon are separate shapes. At 24px tiny internal features intentionally disappear; the miniature overall motif and symbol read through contrast, not through microline details. In the actual gallery, every artwork has a translated text state as well.

## Adapter contract / E163 and E164 handoff

`src/studio/badges/art.rs` validates the single TOML manifest, 7 distinct art IDs, 3 states, 4 source sizes, no duplicate paths, and no authority/award IDs. `Artwork::svg(BadgeState)` and `Artwork::raster(BadgeState,size)` give asset paths relative to `assets/`. Production can lazy load the variants it needs; the proof preloads all 84 for validation. E164 can use the manifest/asset references directly without importing the standalone example or copying materials. E170's `Catalog` parser reads the 25 DE/EN supplemental `badges.*` keys, strictly disjoint from E170 proposals. E120 owns integration into the authoritative locale catalog.

`Gallery::new(Snapshot)` consumes a caller-defined revision, list of `Entry { art, state, detail }`, and `Eligibility`. `Entry.detail` can hold an exact source-provided DE/EN criterion or progress string; this model never calculates it or supplies thresholds. `Gallery::select` changes only the displayed artwork. `Gallery::deliver` validates unique identities and localized text, retains the selection if present, rejects invalid data atomically, and does not infer a new achievement from rejoin/repeated state. When an explicit host `Eligibility::Disabled(reason)` is delivered, previously earned art remains earned but unearned rows show the lock/Unavailable state, and the active progress detail is omitted in favor of the supplied localized reason. No explicit percentage, progress timer, award event, unlock animation, Steam call or persisted achievement. E163 is the only future award authority. E164 decides whether and how to expose historical earned art and ineligible-mode reasons in the final game.

`GalleryView::new(gallery,language)` adds read-only display; call `deliver` and `set_language` from the host, register `BadgeGalleryPlugin` only in an opt-in Studio/browser scope with one `UiLunexPlugins` registration. Native cards are Bevy `Button`s, with a non-modal TabGroup, visual focus ring (distinct from selection), localized state and no picture-only action. E121's actual controller adapter may route nav/activate through normal Bevy focus handling. Selecting a card is not an achievement event. Exact physical controller input, actual campaign state/unlock/rejoin, persisted achievements and E164's real production gallery are not claimed here. The static art browser adds no unlock sound or animation; E164 owns reduced-motion production unlock presentation. Do not separately register this Studio example in `main.rs`.

## Reproduction

```powershell
$env:CARGO_TARGET_DIR='C:\dev\eisplanet-graphics-target'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo rustc --locked --offline --example studio_e185 -j4 -- --cfg eisplanet_e185_audit
$exe = "$env:CARGO_TARGET_DIR\debug\examples\studio_e185.exe"
& $exe --self-test
rustc --edition 2024 --test src/studio/badges/model.rs -o "$env:TEMP\e185-model-tests.exe"
& "$env:TEMP\e185-model-tests.exe"
# Interactive art fixture only:
& $exe de
# Native proof, after acquiring hardware lease, fresh destination:
$sha = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
python -B tools/studio/badges/native_review.py run --exe $exe --sha $sha --repo (Get-Location).Path --out 'C:\dev\eisplanet-e185-native-repro' --sizes 720 uw
```

In the standalone example, `1` delivers mixed artwork states, `2` delivers all locked, `3` all started, `4` all earned and `5` ineligible example. These are explicitly Studio fixtures, not gameplay keys or real unlock actions. Tab moves native focus and Enter selects the focused artwork. Detail includes an actual 24/48/96 physical-pixel strip for each selected artwork/state. The source panel uses native Bevy/Lunex (853x480 / 1680x720 logical test windows, actual 1280x720/2520x1080 on tested Windows scale 150%); different DPI should be reported as measured, not labelled as the old resolution. The `native_review.py` runner requires Python/Pillow and verifies original screenshot/log hashes and true shapes; `pack --native <successful native run folder> --out <new evidence directory>` packages compact JPEGs with retained original hashes. The examples, art sources, generator and proof are separate from E164's production integration.

## Native R2 proof and corrective polish

Base `edb98c3`, final immutable executable R2 SHA-256 `32a0867e33c0291e46ed1a37e94d77b07768e1a2c3a8d3e1a7026ef616a7d78c`. Offline locked optimized DEV build succeeded (14.21s), five [pure model tests](native/model-tests.txt), [CPU manifest/catalog/state executable self-test](native/self-test.txt) and [byte-exact SVG/raster regeneration check](native/svg-check.txt) all passed. The two build warnings about public but unused adapter methods (and inherited E170 unused formatter methods) are benign standalone-example dead-code warnings; no new dependencies or build registration.

**Actual Bevy/Vulkan RTX 5080 native review**: DE and EN, 1280x720 plus 2520x1080, 4 distinct runs x 13 capture states = 52 actual native PNGs, all with `state=true`, 7 visible cards, 84 source rasters ready, 3 actual measured small image sizes, focus/selection and revision validation, no clipping or layout errors, Exit 0. 5 real Tab key press/release events per route navigated from focused Breath to Crystal and through Team/Fleet/Research to Orbit; 6 actual focused Enter activations selected art. Initial focus and later chosen fixture targets were set deterministically, but the tested Tab traversals used Bevy's real TabNavigationPlugin. The exact native button/Tab/host fixture event counts and selected/focused art are logged. The read-only snapshot never changed because of selecting art. Identical disabled snapshot redelivery left selection/state unchanged; no award signal, progress increment, save or animation, and prior earned art remained visibly earned. No physical gamepad certification or live campaign/Steam test claimed.

| State | German 720p | English 720p |
|---|---|---|
| Mixed states | [DE](native/720-de-00-mixed.jpg) | [EN](native/720-en-00-mixed.jpg) |
| Native Tab focus to Crystal, not yet selected | [DE](native/720-de-01-focus-next.jpg) | [EN](native/720-en-01-focus-next.jpg) |
| Enter selects Crystal | [DE](native/720-de-02-selected-crystal.jpg) | [EN](native/720-en-02-selected-crystal.jpg) |
| Native Tab focus to Orbit, Crystal still selected | [DE](native/720-de-03-focus-orbit.jpg) | [EN](native/720-en-03-focus-orbit.jpg) |
| Enter selects Orbit | [DE](native/720-de-04-selected-orbit.jpg) | [EN](native/720-en-04-selected-orbit.jpg) |
| All locked, selected Orbit | [DE](native/720-de-05-locked-orbit.jpg) | [EN](native/720-en-05-locked-orbit.jpg) |
| Locked Breath, 24/48/96 pixel strip | [DE](native/720-de-06-locked-breath.jpg) | [EN](native/720-en-06-locked-breath.jpg) |
| All started, Breath | [DE](native/720-de-07-started-breath.jpg) | [EN](native/720-en-07-started-breath.jpg) |
| Started Orbit | [DE](native/720-de-08-started-orbit.jpg) | [EN](native/720-en-08-started-orbit.jpg) |
| All earned, Orbit | [DE](native/720-de-09-earned-orbit.jpg) | [EN](native/720-en-09-earned-orbit.jpg) |
| Earned Breath | [DE](native/720-de-10-earned-breath.jpg) | [EN](native/720-en-10-earned-breath.jpg) |
| Disabled fixture with historic art, reason instead of progress | [DE](native/720-de-11-disabled.jpg) | [EN](native/720-en-11-disabled.jpg) |
| Identical snapshot delivered again | [DE](native/720-de-12-idempotent.jpg) | [EN](native/720-en-12-idempotent.jpg) |

Wide selected review samples: [DE mixed](native/uw-de-00-mixed.jpg), [EN focus](native/uw-en-03-focus-orbit.jpg), [DE locked Orbit](native/uw-de-05-locked-orbit.jpg), [DE started Breath](native/uw-de-07-started-breath.jpg), [EN earned Orbit](native/uw-en-09-earned-orbit.jpg), [EN disabled](native/uw-en-11-disabled.jpg). UW JPEGs downsampled to 1260px for review (not physical-size originals); the original 2520x1080 PNG sizes and SHA256 for all 52 original native captures are listed in [summary.json](native/summary.json), [build-provenance.json](native/build-provenance.json) and original native logs [720-DE](native/720-de.log), [720-EN](native/720-en.log), [UW-DE](native/uw-de.log), [UW-EN](native/uw-en.log). The 24/48/96 physical size audit used each native original computed node and is independent of JPEG resizing. This is native staged interaction proof, not a continuous screen recording. Static art is motion-safe; a live E164 unlock or audio feature was not requested or added.

R1 passed 52 native stage checks, but visual inspection identified subtle wider rows due to the transparent fourth placeholder cell lacking the real card box model. R2 adjusted only that spacer and added a **one-physical-pixel native column alignment audit**. Compare [R1 mixed gallery](r1-gallery.jpg) and [final R2 same viewport and supplied state](native/720-de-00-mixed.jpg). R1 original hash/EXE are [separate](r1-gallery-hashes.json), not counted in R2's 52 captures. After the fix DE and EN at both resolutions had no misaligned columns, out-of-bounds text/image, clipped controls or missing textures. R2 visual inspection confirmed crisp, differentiated motifs and a clear white focus ring contrasted with amber selection. A historical state may be earned even if the current mode is ineligible; the disabled fixture does not turn it into false active progress.
