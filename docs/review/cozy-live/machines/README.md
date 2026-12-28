# E240 Cozy live: robots, helper and supply

Integrated 11 exact Claude E240 models, 33 GLBs as canonical runtime paths. Every file and aggregate model SHA-256 matches the source manifest. All existing Ground, Effect, Nozzle, wheel, status, Joint and pilot named-node transforms retained exactly (including duplicate signals). Existing game keys, scaling and state logic are untouched. LOD1/2 use conservative visibility-only distance bands. The supply screen geometry is intentionally aligned to the original live instrument overlays: source glass Z planes -0.437, -0.339, -0.2475 and -1.0545; glyph overlay bases remain -0.443, -0.346, -0.258 and -1.063 respectively. Existing status-signal names/geometry and material override paths are preserved. Native compile and game visual acceptance are pending parent integration; this report records CPU-only source/contract tests.

| source model | LOD | runtime path | verified SHA-256 | triangles |
|---|---:|---|---|---:|
| robots/grosser_roboter | 0 | assets/models/bots/grosser_roboter.glb | 8c302562e04e8b2cc00eb3bd9f82219bfc1b8022e646948c10f0e24a7ce60196 | 46736 |
| robots/grosser_roboter | 1 | assets/models/bots/grosser_roboter_lod1.glb | 107fe31605e4a2413f33c397bcd36bc11700ff8b96b46c26d279398dc548bc37 | 24730 |
| robots/grosser_roboter | 2 | assets/models/bots/grosser_roboter_lod2.glb | 881db0620bb4463af201c203a15ccabdf7460773849c2c4dcf21b9a6e10fd070 | 11468 |
| robots/helper | 0 | assets/models/bots/helper.glb | a3419c8977acc82cdf654bc628cdb41ed911d9b53a5ca855b5b2a1ef6aa2c1c1 | 27680 |
| robots/helper | 1 | assets/models/bots/helper_lod1.glb | 605440ebac4417e824f88edf26f49d87426d346b86b2be70975669536f9b4e71 | 14686 |
| robots/helper | 2 | assets/models/bots/helper_lod2.glb | 70bdbabf6a961b0cc78451f990ead9ad712691e73634be2bcd93d849f6527fbc | 9026 |
| robots/kleiner_roboter | 0 | assets/models/bots/kleiner_roboter.glb | a84379a1352efc737e8dd9c76e0f8524b2d3e4a5c0833ca16746eca08b6a73e3 | 34450 |
| robots/kleiner_roboter | 1 | assets/models/bots/kleiner_roboter_lod1.glb | 41298e17583a05501c3dbbfcc91d905765add81c3cec821cbc8aa48e608c52c5 | 18556 |
| robots/kleiner_roboter | 2 | assets/models/bots/kleiner_roboter_lod2.glb | 03a79838f6073775bf787f0b7dcfbd8842983409fb152fc0fb6e47d6567e8e74 | 7944 |
| supply/coupling | 0 | assets/models/supply/coupling.glb | aff05f1defa76c3a296020a3e14a9c7a9f8e576f36d25a35afdcd3e337b5188c | 1296 |
| supply/coupling | 1 | assets/models/supply/coupling_lod1.glb | 3c4e45344884239729c04c12c6f884c1d29bd43638733bc75c050cdcfc34b4e8 | 720 |
| supply/coupling | 2 | assets/models/supply/coupling_lod2.glb | 56d30249387ffaae212d6d6dea7f5132f481a698762593d3f29c86535212ebe5 | 576 |
| supply/gasanschluss | 0 | assets/models/supply/gasanschluss.glb | dfa17d3b398465295e33caf0dc653ef6faa7b5fe9bc9b96d737425e5438edb18 | 13444 |
| supply/gasanschluss | 1 | assets/models/supply/gasanschluss_lod1.glb | 38806a6d9c811aa10140e6554fc317222873c30a8b4b7eccc9eec37af6af7b1a | 7204 |
| supply/gasanschluss | 2 | assets/models/supply/gasanschluss_lod2.glb | 3e8450b5c8adae3019e85efd22929f9de9159f5655d361a5c57cd25032fba804 | 3384 |
| supply/gasfeld | 0 | assets/models/supply/gasfeld.glb | 9f4114f1fcdb1d6c20ca95a1737687b3f61092e19aa451587f5d643a23ad9275 | 4048 |
| supply/gasfeld | 1 | assets/models/supply/gasfeld_lod1.glb | 3bbe8b1037eb33fe601adbbd48f74a8a2a66858105f13d376435618ee7e544e7 | 3212 |
| supply/gasfeld | 2 | assets/models/supply/gasfeld_lod2.glb | 5f740422a17260a69d3f5b8e68289e9204cfa907b4222bf85b528f5432e788f9 | 1716 |
| supply/pipe | 0 | assets/models/supply/pipe.glb | 65407bfe38b7030dece46000d35a67af3c135eeb1fc5cd6dba8097660d9f022d | 1296 |
| supply/pipe | 1 | assets/models/supply/pipe_lod1.glb | 9956242322a6f83a1c554c849653e324a8ded7217fba3f27e27d29ab8c1a2b31 | 720 |
| supply/pipe | 2 | assets/models/supply/pipe_lod2.glb | ef823b3ec2dfe5f75bccc1c4bfdf1c505d8bcbe75d705c8e8dce0c676a5d52cc | 432 |
| supply/pipe_support | 0 | assets/models/supply/pipe_support.glb | b37060bc8aee2d8c4272fc46716ef416f15f6997228d07470bddaa3f3319f0ef | 1408 |
| supply/pipe_support | 1 | assets/models/supply/pipe_support_lod1.glb | 879bd97e95ad84b9057ffc8305e89b953744f201ca9d76bd0e2f82dbe34031ff | 664 |
| supply/pipe_support | 2 | assets/models/supply/pipe_support_lod2.glb | 58d731dc8223cb464a653b6a758ed1b6dd1531cde64e374861fc4d509b66ba23 | 472 |
| supply/pipeline | 0 | assets/models/supply/pipeline.glb | 03b06c4794dbd967ad277d659cc08e56614817a1ee73fa2f9479d74a7cb5a14a | 6728 |
| supply/pipeline | 1 | assets/models/supply/pipeline_lod1.glb | 0da14d84ed185664bf1876c161a5cc7d4ed6fba0867ea831ac9bf8780db10e7b | 3088 |
| supply/pipeline | 2 | assets/models/supply/pipeline_lod2.glb | 96c9c147d49a050e04740b51820093fe168af06219e569c1cadb3de3ccc62317 | 1898 |
| supply/solarzelle | 0 | assets/models/supply/solarzelle.glb | c28097e6f4152a11fe47268a9949443e6656df04d5953072b378239cd248afce | 14582 |
| supply/solarzelle | 1 | assets/models/supply/solarzelle_lod1.glb | e9a092cdb8c756285a90d861368d08bab9df3040555a2f9638be999d99d7a4c2 | 4968 |
| supply/solarzelle | 2 | assets/models/supply/solarzelle_lod2.glb | d64c5d587b8c45f0b1aa8fa5123c355765406ec45a8d3721ca49e5be45aa308b | 1842 |
| supply/speicher | 0 | assets/models/supply/speicher.glb | 91627a32e9df67bc432542ac07438f16f3d53849145fedb7cde1b287b6965d14 | 15200 |
| supply/speicher | 1 | assets/models/supply/speicher_lod1.glb | 594ddbdc367e4e12a07df8faf2e2e3cbbce16ec9a64b282cfaf9c616923b828c | 8440 |
| supply/speicher | 2 | assets/models/supply/speicher_lod2.glb | e2298f6592d6e916db41f33a67ea788fe6e81d964b3f35db0084dcf4d4cd1464 | 4028 |
