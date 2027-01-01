# Worldpack development CPU pilot, 2027-01-01

Scope: real isolated Linux x86_64 CPU pilot of the original project CLI, no graphics, no runtime activation, no player/save/network mutations and no build on Jan's Windows computer. Official Rust 1.101.0; reduced headless dependency harness uses exact pinned Bevy 0.20.1 math/mesh/asset types. All 484 dependency identities match the project lock, apart from the temporary harness root. This is not a full default-feature Windows/Shipping build. Existing OS/architecture-bound source stamp preserved; a Linux pack is not a Windows artifact.

## Baseline 60716d14

Original `examples/forest_worldpack_cpu.rs` and imported modules compiled successfully (1m33s). Exact W1 real CLI pilots:

| Profile | Pages | File bytes | Geometry comparisons |
| --- | ---: | ---: | ---: |
| Small | 5 | 251016 | 30 |
| Medium | 7 | 341463 | 42 |
| Large | 2 | 94937 | 12 |

All 84 actual terrain/water mesh comparisons passed (six near/mid/far edge-count specs per page, real wet cube-face transitions). Test regions, not complete worlds. Seven automated CPU tests passed; the otherwise ignored planned-Homebase-only negative was explicitly executed and passed (47.29s), total 8. W2 actual nonshipping fixture roundtrips: Small 4 region cells/57 admitted plants; Medium 4 region cells/59; Large pilot cell 0/14 plants, 49006 bytes, 62 genuine shore crossings and all six geometry variants exact; Large pilot 277.002s (actual full layout witness dominates). Four-cell Large file bake/readback still running when recorded. Finalized production vegetation is NOT proven by the fixture.

Real warm region read + page decode + Near32 geometry reconstruction vs original procedural generator, median of four repetitions, Dev profile; sets differ per size. Not a complete world start, presented FPS, GPU or Windows measurement:

| Profile | Pack path ms | Original ms |
| --- | ---: | ---: |
| Small (5) | 3.94 | 44.74 |
| Medium (7) | 3.54 | 58.68 |
| Large (2) | 0.72 | 14.89 |

## Directory batching candidate 8577083c5510071993aa45f12538e5ae8983c1b1

Full commit source in separate reduced pinned Bevy CPU harness: 31 imported original files matched against Git blob IDs. Build passed. W1 all three sizes actual pilots and disk verification passed; two new directory boundary/counting regression tests passed. Same logical 28-byte format given the same identity; source stamp intentionally changes because worldpack.rs is part of it. Must recook at new source pin. No old package can be reused by removing provenance checks.

Controlled index-only A/B: baseline 60716d14 vs baseline with **only** candidate worldpack.rs replaced; separate freshly cooked actual Medium region (face 5, u/v 10/10, 16x16, 256 pages). Each 12,002,812 bytes. Identical directory and all payload bytes after fingerprint header; SHA256 c72fb3e9e1f3beaba6ee3beb27018cf123a83861357ef82e0a443c895f4ec150. Both cross-version identity opens rejected as designed. Three actual sampled chunks 16250/16251/16307 x six geometry variants exact in each. 120 warm open values each (8 alternating runs A B B A A B B A, 31 opens/run, first omitted; OS cache and source stamp warm). Median File::open + WorldpackReader::open 110.46 -> 66.01 microseconds (-40%, absolute 44.45 us), excludes reads/reconstruction. Export 3.34 -> 3.53 s with concurrent CPU pilots; no demonstrated export benefit. Ideal maximum Large two-section *directory* operations 196608 -> 96 2048-row block read requests, 56 KiB bounded transfer; not total I/O syscalls or payload reads. No full-size index timing extrapolation. Pure index-only synthetic regression is explicitly not a payload measurement.

Evidence retained on cloud scratch: baseline `worldpack-cpu-harness/proofs/results.json` (per-run exit, monotonic runtime, stdout/pack hashes); `proofs/{small,medium,large}_v1_{pilot,bake,verify,read}.log`, `proofs/{small,medium,large}_v2_fixture_{pilot,bake,verify}.log`, `tests-output.log`, `proofs/homebase_planning_only.log`. Controlled candidate `worldpack-index-harness/proofs/real256_ab.json` individual timings and hashes, `index_tests.log`, `proofs/results.json`; exact full commit `worldpack-exact-harness/{build.log,index_tests.log,proofs/{small,medium,large}_v1_{pilot,verify}.log}`. Original commands: `pilot <assets> SIZE`, `bake <assets> SIZE FILE --pilot`, `verify <assets> SIZE FILE`, `vegetation-pilot <assets> SIZE`, `bake-vegetation-fixture <assets> SIZE FILE --region 5 10 10 2 2`, `verify-vegetation-fixture <assets> SIZE FILE`. 256-page region: `medium --region 5 10 10 16 16`. Build/fixture is development-only, not a feature-complete acceptance.

Next: W3 first isolated canonical road graph section in the same container, after genuine W1/W2 fixture gate; finalized W2 and Windows cooker/reader pair with real same-pin source, platform and profile, actual native terrain/road/vegetation and field/game controls. Keep existing original runtime, save and co-op authority. See `curated-worldpack-pass-20270101.md` for the curated actual station routes, fixed-map content and separate release gates. No duplicate GPU run requested.

## Completed W2 regional readback and W3a road proof (18:10 CET)

Both baseline and isolated directory candidate each completed 21/21 actual CLI runs. Large W2 four-cell fixture file 196337 bytes, 184 admitted original vegetation records (61+42+43+38); baseline bake 284.947s and independent verify 280.518s, candidate bake 278.028s and verify 294.042s, each includes full original layout per command, not page streaming or gameplay. Exact payload/directory bytes after identity header match SHA256 c82b06a21a2e6a3fe4042ce9d46a4a4632e4868c1362b56373f127afbfa27484. Candidate one-cell Large pilot 276.543s. All W2 cases explicitly nonshipping fixtures.

Optional offline compression probe of 256 actual W1 pages: libzstd 1.5.7 level 3 per page, all byte-exact on decode; 9,581,888 bytes including original directory vs 12,002,812 (20.17% smaller), 15.76ms pure decompression together. No new dep, format decision or production integration. Nonrepresentative regional mean extrapolates only W1 to about 210/841 MiB/4.29 GiB; not full-world measured sizes. Evidence `worldpack-index-harness/proofs/offline_compression_probe.json`.

W3a exact feature 83986d2a1d2bd2e6abbf7542d2f33ee28528e715, 32 original input blobs verified, pinned headless build 10.57s; codec duplicate/trailing/foreign/face guard test passed. `road-pilot assets SIZE` exact in-memory original graph roundtrip, complete roads and one terrain/vegetation page each plus explicit empty and sparse missing owner distinction:

| Size | Canonical road rows | Gegenend references | Cross-face | Selected pages | Whole test pack B | Seconds incl original layout |
|---|---:|---:|---:|---:|---:|---:|
| Small |182|182|9|181|72220|8.094|
| Medium |939|939|22|934|180246|42.367|
| Large |4857|4857|53|4825|742678|258.106|

Actual 3/3 pass. Evidence `worldpack-w3-harness/{codec_tests.log,proofs/timing.json,proofs/{small,medium,large}_road_pilot.log}`. This is endpoint graph, not spatial cap queries, actual road mesh or production. W3b source 3ba1d4319bc26850ad9f46d01287f7c2c6850922 extends same container with original village anchor and selected true `place_village_v2` composition (building/entry/footprint/plaza/decor); static checks passed, actual Linux compile and pilot in progress. No finalized station or product cache activation.

## Completed W3b and W4 proof, 18:28 CET

W3b exact source 3ba1d4319bc26850ad9f46d01287f7c2c6850922, 32 original input blobs verified, pinned headless build and `exact_village_codec_bounds_roles_and_absence` passed. Actual `village-pilot assets SIZE 1` for all three: all original anchors and 1 complete original ordinary village composition; all others explicitly unprepared, historical home anchor-only. Small 6 anchors, 5 buildings, 1 plaza, 7 decor, 33 path points, 75126 B, 7.555s; Medium 24/5/1/7/53/186008 B, 34.785s; Large 120/5/1/7/45/760920 B, 257.594s, Exit0, stdout SHA256 3da260d9f153257e6ecb47709b35f1c5b7e48a5fb37d65fddaffcf4bcf016b86. Cloud VM reset during first Large W3b, so earlier temporary raw logs and harness were lost; actual previously confirmed outcomes and hashes recorded above remain in this Main document, not a claim old scratch files are still accessible. One new isolated environment rebuilt with same Rust 1.101.0 and 484 locked dependency identities, restoring only necessary missing test. No repeated W1/W2/W3a.

W4 exact final source **e746cd760fef5fea7cff62856d9255536d87076d**, feature/doti-worldpack-w3-20270101 (stack parent 3ba1d431, 83986d2a, 8577083c). Actual reduced Linux pinned headless original CLI build 11.64s, 32 original Git input blobs verified, `complete_snapshot_order_set_mode_and_bounds` and `exact_village_codec_bounds_roles_and_absence` passed, independent static review W3b/W4 found no concrete blocker. `snapshot-pilot assets SIZE` cooks complete real original-order planning graph including every original V2 village composition, historical home-site as planning witness separate from real station, and exact owner/ref sets. All three original actual layouts reconstructed bit-exactly, complete directory and duplicate/missing/corruption/wrong-mode guards pass.

| Size | Villages | Roads | Buildings | Plazas | Decor | Path points | Bytes | Pilot seconds |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Small |6|182|30|6|44|234|88687|11.142|
| Medium |24|939|120|24|163|1043|246170|42.888|
| Large |120|4857|600|120|795|5611|1081416|244.737|

All Exit0. Total 150 villages, 5978 roads, 750 buildings, 150 plazas, 1002 decor anchors, 6888 path points. Test pack total 1416273 bytes includes limited terrain/vegetation pages, not full terrain surface. The stdout evidence lines (exact source pin above):
- `offline NONSHIPPING COMPLETE PLANNING villages=6 roads=182 home_site=121 buildings=30 plazas=6 decor=44 path_points=234 bytes=88687; historical home-site composition only, not a finalized station` SHA256 a865928c6efbd573a080d44d8284761877095d2f8a4a6fce718f8c8fe9310f0c
- `offline NONSHIPPING COMPLETE PLANNING villages=24 roads=939 home_site=353 buildings=120 plazas=24 decor=163 path_points=1043 bytes=246170; historical home-site composition only, not a finalized station` SHA256 f932f882c761323a19e0dd2d2b6e9b5a96b2b82e8f34ac89f00a0624bb15b2eb
- `offline NONSHIPPING COMPLETE PLANNING villages=120 roads=4857 home_site=2087 buildings=600 plazas=120 decor=795 path_points=5611 bytes=1081416; historical home-site composition only, not a finalized station` SHA256 5dd5253d9b7b573c74121861cb26e3dff8508143f675e1cbcdfd9454a1d54bcf

New isolated scratch logs `worldpack-w4-harness/proofs/{small,medium,large}_snapshot_pilot.log`, `timing.json`, `large_timing.json`, `snapshot_tests.log`, `codec_tests.log`; snapshot tests log SHA256 0322b745a3333b3358a26f64259eee5d04b99bdec8ccbd677822193087ecb6e5, village codec log SHA256 44cd569c7a90c4e496ca18f0846607c2aad384b688c5c89493a2082c7db0b7fc. W3b large fresh log `worldpack-fresh-harness/proofs/large_village_pilot.log`. These paths are temporary cloud evidence, durable counts/hashes here.

Core acknowledged exact production adapter coordination after snow (kernteam-bfb8f69687a9, Main 05ee50c0). All four new source commits remain on feature branch for normal core integration; no final station, completed physical hand polish, runtime graph import, Windows cooker/reader or game-native acceptance. Doti source handed off; no competing runtime, no local builds/worktrees. Visual priorities for next grouped acceptance: exact ground/shore and LOD zipper seams, soft dither transitions without popping, natural biome boundaries, sightlines and reachable first local objective from actual selected station, rounded continuous melt edges, stable shadow/water/material continuity, no visible cracks or duplicate station. Region parity alone cannot establish art quality; matched native captures and movement witness required. See `worldpack-product-import-handoff-20270101.md` for exact core implementation boundary.
