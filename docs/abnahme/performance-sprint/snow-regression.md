# PERF-SNOW-CPU-REGRESSION: unabhaengiger nativer Rust-Beleg

31.12.2026; Kandidat `295b95356b8739c97a4c93cb9a2f184ed62c6e84`, Parent und Vergleichsstand `e5fc3eb20fc4bd95f9210e2f91d54ea23bb7a740`. Reservierung `68e9278c`. Kein Quell-/Asset-Eingriff, kein Cargo- oder GPU-Build.

## Tatsächlich ausgeführte Prüfung

Isolierter `rustc --edition 2024 --test -C opt-level=1 -C debuginfo=0` des echten `global_frost_render.rs` mit dessen echten `preview_round_contour.rs`, `thaw.rs`, `streaming.rs`, `preview_streaming_mesh.rs`, `terrain.rs` und deren Untermodulen. Der Wrapper exportiert reale vorhandene `bevy_math`, `bevy_mesh`, `bevy_asset`-Typen, keine Platzhalter. Ebenfalls die bereits kompilierten `fastnoise_lite`, `serde`, `postcard` und vorhandene winapi-Linkpfade. Kein neuer Cache. Die Datei `actual_snow.exe` war 40.827.208 Bytes gross. Der Testaufruf `--test-threads=1 --nocapture global_frost_render::tests` ergab **19/19 PASS, 0 Fehler, 0 ignoriert; 0,25 s**, 61 andere Tests gefiltert.

Kompakter reproduzierbarer Wrapper (Pfade an eigenen Worktree anpassen):

```rust
#![allow(dead_code,unused_imports)]
extern crate self as bevy;
pub mod math { pub use bevy_math::{DVec2,DVec3,Vec3}; }
pub mod asset { pub use bevy_asset::RenderAssetUsages; }
pub mod mesh { pub use bevy_mesh::{Indices,PrimitiveTopology,VertexAttributeValues}; }
pub mod prelude { pub use bevy_mesh::Mesh; }
#[path="<worktree>/src/forest_planet/thaw.rs"] mod thaw;
#[path="<worktree>/src/forest_planet/terrain.rs"] mod terrain;
#[path="<worktree>/src/forest_planet/streaming.rs"] mod streaming;
#[path="<worktree>/src/forest_planet/preview_streaming_mesh.rs"] mod preview_streaming_mesh;
#[path="<worktree>/src/forest_planet/global_frost_render.rs"] mod global_frost_render;
```

Der Root-Build nutzt ein anderes Profil; dies ist eine echte CPU-/Mesh-Regression und keine vollstaendige Anwendungskompatibilitaet. Zwei anfängliche Harness-Fehler (Vec3-Reexport, fehlender winapi-Link-Suchpfad) wurden ausschließlich im temporären Wrapper/Compileraufruf behoben. Finaler nativer Link sowie alle Tests bestanden.

## Exakter Vorher-Nachher-Vergleich desselben echten Schmelzfalls

Der Baseline-Quelltext wurde exakt aus `git show e5fc3eb2:src/forest_planet/global_frost_render.rs` in einen temp-Weg kopiert; einzig der Untermodulpfad und eine `println!`-Zeile für Ausgangs-Counts angepasst. Alle eingebundenen Abhängigkeiten sind nach Git-Diff zwischen den beiden Ständen identisch. Derselbe Test `exact_bevel_preserves_area_and_earth_and_has_intermediate_normal_thickness`, identische Terrain-Seed 42, Radius 2.000 m, Referenzdreieck, ~11cm-Atemkreis, Nominaldicke, Frost und Compiler-/Rlib-Auswahl. Baseline 1/1 PASS; Kandidat im 19/19 Lauf PASS.

| Echte Geometrie / Reed | Baseline e5fc3eb2 | Kandidat 295b9535 | Änderung |
|---|---:|---:|---:|
| Vertices | 3.879 | 2.904 | **-25,14 %** |
| Dreiecke | 7.069 | 5.117 | **-27,61 %** |
| Indices | 21.207 | 15.351 | -27,61 % |
| Logisch gescannte Zellen | 53.361 | 53.361 | 0 |
| Autoritative Fläche (m²) | 0,009975613 | 0,009975613 | exakt |
| Clear-Projektion (cells²) | 85,91110691 | 85,91110691 | exakt |
| Covered-Projektion (cells²) | 10613,84399513 | 10613,84399513 | exakt |
| Zero-edge Vertices | 102 | 102 | 0 |
| Hanging/cracks/coincident mismatch | 0/0/0 | 0/0/0 | 0 |
| Maximaler Gap | 0 m | 0 m | 0 |

Die Kandidat-interne A/B-Toleranzprobe isoliert den Beitrag der positiven Quad-Mittelpunkt-Entfernung **nach** den anderen Optimierungen: 3.019 -> 2.904 Vertices, 5.347 -> 5.117 Dreiecke, 242 -> 357 vereinfachte Quads. Maximal gemessener Mittelpunktfehler 0,00007682 m (0,07682 mm), Normalenchord 0,00798016; Position innerhalb 0,15-mm-Cap, normal innerhalb 0,008-Cap. Die Autoritaet, Flächenbilanz und echte geclippte Schmelzkante bleiben gleich. Die 3.019/5.347 Zahlen sind **nicht** der alte Commit, sondern strict-Toleranz auf dem neuen korrekten Algorithmus.

## Weitere reale Belege

- `tile_row_partition_matches_individual_canonical_cell_reads`: PASS (8192 legacy, fein legacy und compact, large compact; pristine und zwei echte Schmelzstufen). Rechteckfolgen exakt.
- `canonical_grid_crossing_preserves_both_exact_coordinates_and_winding`: PASS; Kreuzungspunkt exakt, positive und umgekehrte Winding-/Flächenidentität.
- `positive_quad_removes_a_submillimetre_center_but_never_a_zero_crossing`: PASS; alte Center-Toleranz verwirft 0,06-mm-Bump, neue erhält alle vier Randvertices und zwei Dreiecke, negative Ecke wird nicht vereinfacht.
- `GLOBAL_SNOW_LOCAL_CROSS_TRIANGLE exact=2 distant_opaque_probes=36`: PASS. Keine konkurrierende Atmung/Progression.
- `GLOBAL_BEVEL_COARSE_CHORD edge_points=591 max_error_m=0.000000000000`; `GLOBAL_SNOW_SEAM near=32 far=8 shared_vertices=9 max_error_m=0.000000000000 dirty_visible=2`: PASS.
- `GLOBAL_BEVEL_CUBE_JUNCTION { hanging: 0, cracks: 0, coincident_mismatch: 0, max_gap_m: 0.0 }`, `GLOBAL_BEVEL_CUBE_SEAM matches=68 tapered=11 max_error_m=0.000000000001`: PASS.
- `GLOBAL_SNOW_BEVEL_REGION_INDEX regions=576 affected=88 unaffected=122 checks=466`: exakte Brute-Force-Entscheidungen ueber Face-Grenzen PASS.
- `GLOBAL_SNOW_BOUNDED_RETRY 1->2 exact stable mesh, fresh cells per pass <=9`: PASS, keine Veröffentlichung unvollständiger Kandidaten.
- Weitere bestehende Cache-/Dirty-Routing-/Kanten-/opake-/Vertex-Attribute-/Deferred-Gates alle PASS.

**Rest-Gate:** Der 25/28%-Geometriebeleg bezieht sich auf genau dieses echte kleine Terrain-Dreieck, nicht auf den ganzen Planeten, insbesondere nicht auf die komplette 24-Dreiecke-Chunkszene aus Nutzerspieltest. Keine erfundene FPS-Zahl. Zentraler optimierter Build, identischer nativer Kamerapfad inklusive Auftauen, Vorher-Nachher Frames p50/p95/p99 und isolierte visuelle Begutachtung der user-abgenommenen opaken Kante sind noch erforderlich. Keine Änderungen an E247/E250-Ticketstatus.
