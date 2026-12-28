# E240 Cozy live: Spieler, Handschuhe und Jetpack

21 GLB-Dateien unverändert aus dem geprüften E240-Manifest übernommen. Gegen den bisherigen produktiven LOD0 geprüft: sämtliche Nicht-Mesh-Knoten inklusive kompletter Elternpfade und Transformdaten, sämtliche Skin-Joint-Pfade samt byteidentischen inversen Bindematrizen, sowie gültige Joint-Indizes und normierte Gewichtssummen jeder skinned Primitive. Die alten visuellen Mesh-Namen sind teilweise durch Art / ... ersetzt, die vertraglichen Knoten bleiben unverändert. SHA-256 pro Datei und kombinierter Modellhash stimmen mit dem Manifest überein.

| Kanonische Datei | Vertragsknoten | Skins | Geprüfte Skin-Vertices | SHA-256 |
|---|---:|---:|---:|---|
| assets/models/player/host.glb | 31 | 10 | 624 | a2ce1b5cc70ab4b503a507192834ec26473f80c00ea9f3769111d54cba34c01f |
| assets/models/player/host_lod1.glb | 31 | 10 | 624 | 96cef2d454944484f0c43cf93737844667f82712305d84c2eefdbee6a8d9f4a8 |
| assets/models/player/host_lod2.glb | 31 | 10 | 624 | 2b878504c9c7cf2fe90a0cbc012e8f0c6b603e0f84768c4cb2568a63a24ab85d |
| assets/models/player/guest.glb | 31 | 10 | 624 | b94a9630320a12d0c7d37dad4edaa445964ac92b9eecb33eeff3ed6e476e9bae |
| assets/models/player/guest_lod1.glb | 31 | 10 | 624 | 3ef50ba7bb8455554189337d27ef967af1aae3f6461fb07e006d86579a7bc3ec |
| assets/models/player/guest_lod2.glb | 31 | 10 | 624 | de042d4e364ff6a94e6f03b05d629f28b0e4636ee6c37760f93a54a4cda3d0c5 |
| assets/models/player/host_seated.glb | 31 | 10 | 624 | 666790d4fe6c0674b171c51c7ff7e18581a394975a3f5c82d79c39161f2720b0 |
| assets/models/player/host_seated_lod1.glb | 31 | 10 | 624 | aaa0f793bd45027b37ea3a000d6e2c13f5e2a3e1c04ebadbdeac3fd247746741 |
| assets/models/player/host_seated_lod2.glb | 31 | 10 | 624 | b0edca4734d2c42744b26c20f426b47fe65d0884272c108dc99168dc6abbee7c |
| assets/models/player/guest_seated.glb | 31 | 10 | 624 | 1fe050bdbd88ea10f5722e10bddb18308536561d0bea92e60ead9b7246c11bd5 |
| assets/models/player/guest_seated_lod1.glb | 31 | 10 | 624 | d9cc9a797a73afa7498635cd2a1e505b474b9c50b34a7d6d3ab3bd984fd5fbdf |
| assets/models/player/guest_seated_lod2.glb | 31 | 10 | 624 | 997e31b0d0b75a9d004fc0b22441b4a17e9ad118dd0179efcad27392504a4729 |
| assets/models/player/hand_l.glb | 10 | 4 | 200 | b8822ca503a30dd56dee9513fe505d64d5e268de782c31a7f7064633f4b99ff2 |
| assets/models/player/hand_l_lod1.glb | 10 | 4 | 200 | 858682efffc09523ab4e789004f18082e56296e598b27f9fc30f9ffc6d5de96f |
| assets/models/player/hand_l_lod2.glb | 10 | 4 | 200 | c2db63ba215f262b5a919222e592faf4b713f751bcf4472d04c9f4a176f7f275 |
| assets/models/player/hand_r.glb | 10 | 4 | 200 | 4465b1bb4df0c351ed04f510f1511c67eba01880225c456877fd705c54d36417 |
| assets/models/player/hand_r_lod1.glb | 10 | 4 | 200 | 7af482002a6aeeeccd089f4f10ac9a9f2650fbd2ae59dbf293d7e5907478c0f7 |
| assets/models/player/hand_r_lod2.glb | 10 | 4 | 200 | 637185195cac69dbd912697d62d0ff6521bac3733446165d45f65e14034fcbf7 |
| assets/models/jetpack/jetpack.glb | 7 | 0 | 0 | a23926e5fede1db93d3a90c2657df18b4eefc42f963acaaba9fdf8873a1afebe |
| assets/models/jetpack/jetpack_lod1.glb | 7 | 0 | 0 | 01fc3c51b46728c1f12b2af02335331b91d13db484a675f6f20dc33ee74d4a8e |
| assets/models/jetpack/jetpack_lod2.glb | 7 | 0 | 0 | 4b640b80bf13a8eee9c7779682431e7606f4e0c188197a71614c9d323a6eead6 |

Runtime-Referenzen: src/models/player.rs (stehend und Ego-Handschuhe), src/models/transport.rs (sitzende Fahrer), src/models/jetpack.rs (Jetpack). Kanonische LOD0-Pfade sind unverändert. LOD1/2 liegen begleitend vor; tatsächliche Umschaltung und native Griff-/Sitz-/Bewegungsprüfung nicht hier abgenommen. Keine Quellcode-, Effekt- oder Sandbox-Änderungen.
