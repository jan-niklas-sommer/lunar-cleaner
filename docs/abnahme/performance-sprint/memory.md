# Performance-Sprint: kanonischer Frostspeicher (PERF-MEMORY-CORE)

**Basis:** `e5fc3eb2` (tatsaechlich gestarteter integrierter Spieltest). Reservierung `3ed3dffe`. Keine Aenderung an Geometrie, Assets, Gameplay, Host-Autoritaet, Progression, Save-/Koop-Protokoll oder Formatversion. Nur `frost_tile_store.rs` plus Wire-Regression in `global_paged_frost.rs`.

## Befund und Korrektur

`TileStore::merge_validated_tile` ging fuer jede eingehende gemischte Kachel, auch ein identisches oder aelteres Delta, direkt in `MortonShards::get_or_insert_with` und `Arc::make_mut`. Ein gueltiger, unveraenderter Replica-Replay detachte damit bei gepinntem Cut den Index-Root, den Morton-Shard und die Blatt-Vec. Bei 2.048 gemischten 16x16-Kacheln in einem Shard sind das 524.288 kopierte Scalar-Bytes plus Indexknoten und Arc-Allokationen fuer **null** veraenderte Zellen.

- Vergleiche autoritative Werte lesend. Bei einem monotonen No-op bleibt die komplette geteilte Index- und Blattstruktur erhalten; der vorhandene kanonische Nullfall wird weiterhin zu Clear reduziert. Nur ein echtes Minimum-Update darf COW ausloesen. Das erste wirklich kleinere Byte begrenzt die mutable Schleife; unveraenderter Praefix wird nicht neu geschrieben. Neu eingefuegte Mixed-Kachel wird einmal kopiert (kein Minimum mit sich selbst).
- Bereits existente Mixed-Kachel ist wegen der disjunkten kanonischen Indizes garantiert nicht in Clear-Runs: beim Delta-Merge keine redundante Clear-Predecessor-Abfrage. Fuer fehlende Mixed-Kachel wird die exakte Ein-Kachel-Morton-Range geprueft (u64-Endpunkt auch bei 2^32).
- `canonicalize_changed` liest den Zustand nur einmal statt zweimal und gibt nach einer bewiesenen Null-Promotion direkt denselben Clear-Snapshot zurueck. Kein neues Cache-/Frostmodell, keine Rundung und kein anderer Receipt-Wert.
- Der allgemeine `get`-Pfad und `mixed_or_insert` sind **absichtlich unveraendert**. Der untersuchte Mixed-first-Ansatz beschleunigte Mixed-Hits, war aber fuer Clear-Hits zu langsam (erste Vorprobe: 46,673 -> 84,833 ms/1.024.000 Reads); auch adaptive Index-Reihenfolge brachte keinen stabilen Vorteil. Diese Varianten wurden verworfen. Kein Durchsetzen eines scheinbar schnelleren Spezialfalls auf Kosten des normalen Spiels.

## Echte lokale Regressionen (31.12.2026)

Eigenstaendiger `rustc 1.99.1`-Test der **tatsaechlichen** `src/forest_planet/thaw.rs` samt eingebundenen ClearRuns-, TileStore-, CompactCodec- und PagedFrost-Modulen, `--edition 2024 --test -C opt-level=1 -C debuginfo=0`, bereits vorhandene `serde`, `bevy_math` und `postcard` rlibs, kein Cargo-/Bevy-/GPU-Build. Wrapper bindet nur den echten `bevy_math::DVec3` an den verwendeten `bevy::math`-Pfad:

```rust
#![allow(dead_code,unused_imports)]
extern crate self as bevy;
pub mod math { pub use bevy_math::DVec3; }
#[path = "<worktree>/src/forest_planet/thaw.rs"]
mod thaw;
```

**34 bestanden, 0 fehlgeschlagen, 1 bewusst ignoriert (vorhandene E250 Fleet-100m2-Probe), 2,65 s.** Enthalten: vier ClearRuns-, drei CompactCodec-, drei PagedFrost-, zwei neue TileStore-Tests sowie der gesamte regulaere Thaw-Kern einschliesslich exakter Receipt-Bits, Legacy/Compact-Paritaet, Wide Raster, Pin/Restore, Brush-Seams und monotone Replica. Neue Testnamen:

- `duplicate_and_old_mixed_replay_keeps_pinned_root_and_leaves_shared`: 2.048 gemischte Blaetter, 4.096 identische/aeltere Merges, unveraenderte Root- und Blatt-Arc-Identitaet; 1 echte Mutation detacht nur das eine Scalar-Blatt (256 Bytes), Pin bleibt exakt und Successor-Pruefung in beide Richtungen stimmt.
- `compact_lookup_merge_and_promotion_match_legacy_exactly`: Wide-Morton-Endpunkt, Face-Grenzen, invalid/pristine, Mixed-Overlap bis Clear, lokale Promotion; Snapshot/Restore und Bytes der Mixed-Blattwerte bleiben exakt.
- `no_op_replica_replay_preserves_exact_paged_bytes_and_pinned_cut`: gepinnter PagedSave-Stream nach identischen/aelteren Deltas bytegenau identisch; echte Mutation veraendert Stream, alter Pin bleibt verifizierbar, falscher Stream wird abgelehnt, Restore ist exakter bidirektionaler Successor.

`git diff --check` sauber; `rustfmt --check` parst (bestehende nicht-rustfmt-Dateien zeigen gewoehnliche Formatdifferenz). Keine vollstaendige Anwendung kompiliert oder gestartet.

## A/B-Mikrobenchmark (isoliert; keine FPS-Aussage)

Tatsaechliche alte `frost_tile_store.rs` aus `git show e5fc3eb2:...` und Kandidat im **selben** nativen `rustc -C opt-level=3 -C debuginfo=0`-Programm; gemeinsame echte `frost_clear_runs.rs`, identische Testtypen, vorhandenes Serde. 2.048 Mixed + 2.048 Clear + 2.048 pristine Keys auf demselben Face/Shard, 16x16, side 65.536, Scalar 100 im ersten Byte und 255 sonst. Pro Leseprobe 500 Durchlaeufe, pro Replay-Probe 100 frisch gepinnte gemeinsame Cuts mit je 2.048 identischen Delta-Zeilen. Eingabe und Ergebnis via `black_box`; sieben abwechselnde A/B-Paare, Median. Ryzen 9 3900X; sonstige Rechnerlast nicht kontrolliert, daher Richtungsbeleg, keine Garantie der Gesamtleistung.

| Workload | Alt | Finaler Kandidat |
|---|---:|---:|
| 1.024.000 Mixed-Reads | 118,407 ms | 117,786 ms |
| 1.024.000 Clear-Reads | 50,070 ms | 48,725 ms |
| 1.024.000 pristine-Reads | 92,823 ms | 85,197 ms |
| 204.800 identische Replays aus gepinnten Cuts | 133,638 ms | **39,620 ms (3,37x)** |
| 2.048 neue Mixed-Merges | 0,973 ms | 1,041 ms |

Die Reads haben identischen Quellcode, deren Zeitdifferenzen sind Messstreuung. Neue Mixed-Merges lagen in dieser Probe 0,068 ms hoeher; keine Beschleunigungsbehauptung fuer diesen Pfad. Der 3,37x Effekt betrifft idempotente Replica-Merges mit gepinnten Cuts, nicht die Host-Framezeit oder Grafik. Die Arc-Identitaets-Regression ist deterministisch und belegt ausbleibende Copy-on-Write-Kopien unabhaengig von Timingrauschen. Reale Profilierung muss erst zeigen, wie viel der Pfad zur Nutzer-Frametime im Koop beitraegt.

## Rest-Gates

Gesammelter Anwendungsbuild am exakten integrierten Commit, E247 visuelle Geometrie-/Kantenprobe durch Schnee-Agent und E250 native Solo-/Host-Gast-Playtest mit Framezeitprofil und Paged-Save/Rejoin, 100m2 Fleet-Probe sowie Byte-/Receipt-Pruefung. Der Storage-Patch ist kein isolierter 60-FPS-Nachweis und kein Ticketabschluss.
