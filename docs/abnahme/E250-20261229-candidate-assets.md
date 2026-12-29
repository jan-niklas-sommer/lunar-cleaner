# E250 / E271 – actual isolated original HD asset contract, 2026-12-29

Exact source `19f87fb663fdc9b398554931b2705bfa03efac29`. Separate local evidence root `E:\lunar-cleaner-playtests\E250-QA-19f87fb6\candidate-assets`; fixed read-only source checkout, no product release, no native launch, no Cargo/GPU.

1. `python -B tools/forest_fleet_assets.py --rev <full pinned commit> --out <fresh isolated runtime root> --fieldbook --weather --owner-trees`: Exit 0, 19.847s. 748 payloads / 396353609 bytes; 44 families / 132 tree LODs, 39 HD and 15 byte-pinned aliases, 93 original LODs. Manifest SHA256 `BD1C192DD557614B6B647C9D0B064C766595BC5201C77E273312EFF4D7C0FD1C`.
2. Identical flags plus `--verify-only`: Exit 0, 6.035s, manifest unchanged.
3. Independent `python -B tools/forest_candidate_assets.py --repo . --source-commit <full pinned commit> --manifest <staged manifest> --owner-trees --release-contract normal-station-hd`: Exit 0, 11.328s. 694 ordinary roots + 54 pinned files; 455 GLB actual URI closure, 3449 edges, 74 ordinary dependencies, 20 immutable base/station/fleet pins. `assets_verified_only`; no runtime acceptance. Original notice plan returned 44 entries.
4. 44 exact original Git-blob notices copied from the verified plan into separate isolated notice directory, 411034 bytes. Independent `forest_release_asset_contract.py` exact selected source/notice-root check Exit 0, 7.385s; `packaged_asset_notices_verified=true`. No Cargo dependency notice closure, commercial licensing approval, complete package or release claim.

Actual raw logs (SHA256):
- `stage.log` `1A91008B62355235CB55A4E81DBDB4F4F8C1C005FE9126C941C7F1B4BC49`
- `verify-only.log` `C5B94B13A0F792F86D2FEDE394A036A383B89F0AEC5BCC1935992C08723D1CAD`
- `independent-candidate.log` `5B20BE5496EA2DDBD9FEA65DA8BA54F111B8DE83899D701462BBB2A6E1885E22`
- `notice-copy.log` `11C0963474EBEAED933A24AF7A1523E11EC4A1413F0E00E8C70A1F9450440E14`
- `independent-notice.log` `C69388EFB4906077DB2A1EB0AFEF261C36BAA7E90AACE7D2B27A6CC784E67454`

Rest gates: real compiler artifact, full immutable packager and dependency closure, cold starter and save isolation, native Solo/Koop/graphics/audio/performance proof. E271/E250 remain open; historical 3781 test candidate untouched.
