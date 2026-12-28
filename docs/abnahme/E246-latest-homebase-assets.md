# E246 latest Homebase asset package / approved original vegetation

**Status: exact fresh fleet package verified. Local entry typecheck succeeds. This is package/source validation, not a native GPU or two-window play acceptance.**

## Revisions and staging correction

The requested base `43376730` contains the external Homebase-Life merge `00e5771d` (asset implementation `1d5849fa`). The first real fresh stage at `E:\lc-stage-main-43376730` failed closed in `nature_family_report`: `Missing Rust vegetation catalog: TREES`. This was a real downstream parser regression from the approved shared measured tree-table extraction, not missing vegetation or an art defect. That directory remains preserved and explicitly untrusted: 592 partial files, **no** asset manifest. Do not select it for play.

The narrowly authorized parser correction `07ec235343b1eaf87ce1e71370405c39f95f3af8` (based on reservation update `e6c997e9`) changes only `tools/forest_preview_assets.py` and the independent `tools/test_forest_approved_nature.py`. Both now read the exact imported `vegetation_icicle_anchors.rs` table through Git at the same requested revision; they verify that the local entry actually imports and consumes `TREES`. The other local catalogs remain in `preview_layout.rs`. A historical fallback is allowed only when the actual old local `TREES` exists and is not ambiguous with the shared import. No working-copy fallback and no fabricated duplicate table. Four self-tests pass, including old and new valid forms, missing/wrong import or reader, unused import, duplicate old/shared table. Actual historical revision `64182ea9` independently passes the approved-source audit, proving the genuine old table works without accessing any shared source. No fleet wrapper, homebase, art, gameplay or vehicle modules were edited.

## Exact fresh candidate

Fresh stage retained at **`E:\lc-stage-main-07ec2353`**, manifest source exactly `07ec235343b1eaf87ce1e71370405c39f95f3af8` (rather than the previously failing 43376730). Reproducible commands from the fixed revision:

```powershell
python -B tools/forest_fleet_assets.py --out E:\lc-stage-main-07ec2353 --rev 07ec2353
python -B tools/forest_fleet_assets.py --out E:\lc-stage-main-07ec2353 --rev 07ec2353 --verify-only
python -B tools/test_forest_approved_nature.py --repo E:\lc-core-next-latest-homebase-assets --rev 07ec2353 --stage E:\lc-stage-main-07ec2353 --fleet
```

All three completed successfully:

```
FOREST_NATURE_SELECTION_OK families=44 sources={'approved': 44, 'claude': 0} exact_lods=132
FOREST_ASSET_STAGE_OK files=592 bytes=276846074 {'glb': 444, 'glb_external_textures': 246, 'png': 105, 'wav': 34, 'toml': 1, 'ttf': 3, 'wesl': 5} external_refs=3105 unique=49
FOREST_ASSET_VERIFY_OK files=592 bytes=276846074 ... external_refs=3105 unique=49
FLEET_ANCILLARY_OK models=15/15 map_icons=3/3 fleet_audio=15/15 all_wav=34 exact_git_manifest_disk=true
FOREST_APPROVED_NATURE_OK errors=0
```

Independent full physical-file audit (not limited to the approved subset): exactly 592 manifest payloads and **593 physical files including the manifest**. Every relative runtime path is unique case-insensitively and contained by the candidate directory; every payload's actual byte count, SHA-256, Git blob SHA-1 and selected revision Git-tree object match. No unmanifested/missing file, no Claude vegetation bank. Manifest SHA-256: `5e976207a1e36e88fbbf36b4304c8bc08281f7e235dbd5dd3c29763baab2baa1`. Source and reviewed original vegetation gallery are exact: 44/44 owner-approved families/132/132 LODs, all local and global loaders use `forest/nature/`, both rejected Claude alias banks absent. Fifteen vehicles, three map icons and all 34 WAV files verified by the strict fleet gate. All external GLB references are root-contained and staged from the exact selected Git objects; 49 unique referenced dependency paths, 3105 references across all models. Additional Homebase files are not treated as unvalidated exceptions; they are part of the full exact-byte verification.

## New Homebase Life content

All nine relevant original source GLBs, two atlas PNGs and 46 unique Homebase GLB dependencies are byte-identical to the external merged base 43376730 and present in the new candidate. Independent stdlib GLB parsing checked binary headers/buffer bounds, triangle count, actual animation names/target nodes/samplers and strictly ordered finite keyframe input times. Independent PNG parsing verified every chunk CRC, decoded RGBA8 row length and atlas dimensions. The complete nine-GLB triangle sum is **475,814**. Actual data:

| Runtime source relative to `forest/claude/` | LOD0 / LOD1 / LOD2 bytes | Triangles LOD0 / 1 / 2 | Animation |
| --- | ---: | ---: | --- |
| `infrastructure/base/models/homebase_lodN.glb` | 13,021,196 / 7,364,188 / 4,071,104 | 223,958 / 122,582 / 57,942 | `Leben` 12s (66/64/56 channels), `Fortschritt` 100s (96 channels each) |
| `tiere/katze_lodN.glb` | 1,961,000 / 1,035,248 / 599,600 | 39,060 / 18,028 / 8,004 | all five clips (33 channels each): Gehen .84s, Stehen 6s, Sitzen 12s, Putzen 5.2s, Schlafen 4.4s |
| `tiere/koerbchen_lodN.glb` | 102,704 / 37,796 / 22,908 | 4,048 / 1,392 / 800 | static basket |

Homebase LOD0 actual material count 55 (LOD1/2 53), external dependencies 46/40/40, 46 unique, all exact staged files. Actual LOD0 nodes include `Kaminfeuer_Flamme_0..4`, `Suppentopf`, `Suppentopf_Spiegel`, `Suppentopf_Einlage_*`, `Suppentopf_Blase_*` and `Suppentopf_Loeffel`; the `Leben` clip exists. Cat and basket use embedded vertex-color geometry, no external texture dependencies. Cat clip names and measured durations match `homebase_life.rs` constants exactly. Source `LENGTH` and `STRIDE_M=.2581` are kept unchanged (stride is the authoring/runtime source contract, not independently measured from physical motion here).

| Atlas path | Actual dimensions/grid | Source SHA-256 |
| --- | --- | --- |
| `forest/claude/effekte/kaminfeuer.png` | 1536×1024 RGBA8, 6×4 = 24 cells, 565,557 bytes, 16 fps source | `071037a07f286464290ae26b0f233016cc52d778effa296a4d5c2db5ddee42d7` |
| `forest/claude/effekte/dampf.png` | 1024×1024 RGBA8, 4×4 = 16 cells, 118,822 bytes | `42b9e139ad14e36e9a97fedc3ddafc3cdbfbc974d672506d59c6220cc2a3d51a` |

Both atlas hashes correspond to their actual tracked atlas manifest. Runtime `homebase_life.rs` requests exact staged LOD0 cat, basket, fireplace and steam paths; `preview_homebase.rs` selects the exact homebase model prefix. In the actual local entry, `HomebaseLifePlugin` is registered and attaches only to the loaded `base/models/homebase_lod0.glb` suffix; lower LODs have animations/assets but the current Life presentation requests LOD0. The external merge deliberately preserved the global entry: as of this exact revision, `HomebaseLifePlugin` is only registered by `forest_planet_play.rs`, **not** by `forest_planet_global_play.rs`. Thus the packaged global geometry is present but a living cat/fire/soup in the unified global game must not be claimed from this package check alone. Cosmetic life sources have no new gameplay/contact/authority ownership.

Actual local `cargo check --locked --offline --example forest_planet_play -j1` with E-drive target, Dev-Debug=0, Incremental=false succeeded (13.96 s, Exit 0, 23 existing warnings). No GPU/visual/animation playback was executed. Native global Homebase-Life registration, camera/lighting correctness, visible animation timing and real in-game quality remain separate owner gates. The candidate stage is retained for the root's next approved launch/build; the untrusted partial old stage was not deleted or reused.
