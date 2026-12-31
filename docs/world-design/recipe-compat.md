# V2-Weltrezept: explizite Identität, keine automatische Migration

**Stand:** `7613b688` (Medium-Katalog `15036da8`), V2-Dorfmodul `95991fd9`. Scope: `terrain.rs`, `planet_size.rs`, `global_save_adapter.rs`. V2 ändert die Standort-/Slot-Rezeptur, **nicht** das physische Erdprofil oder Frostauflösung. Keine Standardaktivierung; kein Speicherschema-Wechsel.

## Vertrag

- `PlanetSizeProfiles::from_toml` akzeptiert weiterhin ausschließlich Konfigurationsversion 1; `get` und `from_frozen_geometry` liefern weiterhin V1. `PlanetSizeProfile::with_curated_layout()` ist ein expliziter, separater V2-Kandidat für neue Welten mit exakt denselben eingefrorenen Größenwerten. `from_terrain` rekonstruiert ausschließlich den tatsächlichen Marker V1/V2, keine Annahme aus Radius/Raster; andere Versionen/biome-Versionen werden abgelehnt.
- `ForestTerrain::with_selected_recipe` erweitert ausschließlich die Versionsprüfung des Markers 1 auf 1 oder 2. Die bestehende Methode, Erdhöhen, Wasser, Habitate, Samen und Einstellungen bleiben byteidentisch. Legacy ohne Marker bleibt unverändert.
- `GlobalSaveProfile::rebuild` und `recreate_terrain` arbeiten weiter auf dem tatsächlichen eingefrorenen Profil. V2 nutzt einen separaten Hash-Domainprefix und das tatsächliche vollständige Placement-Quellmodul `world_design/village_layout.rs` plus den vollständigen Placement-Entry. V1/Legacy laufen durch den bisherigen E244-Hashpfad nach der exakt geprüften Entfernung der neuen reinen V2-Erweiterungen. Kein allgemeines Marker-Strippen, keine Annahme, dass eine beliebige neue Quelle semantisch gleich sei.
- `FOREST_TERRAIN_VERSION` und `FOREST_LAYOUT_VERSION` bleiben unverändert. V2-Dorfslot-IDs sind nicht V1-kompatibel; keine Umbuchung, Umdeutung alter Frost-/Bauteil-IDs oder automatisches Upgrade.

## Exakte byteweise Projektion

Digest ist die bestehende vierbahnige FNV-Rezeptfunktion inkl. Längen-/Name-Domain, CRLF-Normalisierung und abschließender Null. Keine Sicherheits- oder Signaturbehauptung.

| Quelle | exakter isolierter Digest |
|---|---|
| `terrain.rs`, V1 vor Guard | `7a8df1641394a71369bfe6ffd75d5349c41d576a514a51243bda8b68405d1397` |
| `terrain.rs`, V1+V2 Guard | `76de150a0f210e3d47a0e8f5aec46706b8e4e51b63e114e531aa72e0870a32e3` |
| `preview_world_placements.rs`, Ausgangsstand | `4f2493b9619057f71ae62276c694154da1b866908d3ef1d27cbe2c5c48dbe7ce` |
| Placement V2 nur Re-export (`95991fd9`) | `67d63acef3169c6f5c61dd699c2165824dbdb651dd49e330f253a94057ab7003` |
| Placement Re-export + vereinbarter exakter 3-Zeilen-Dispatch | `613be08dc5e78e81f60c67a4559008c33be443e162a538ae204331bdbacafbaf` |

Die Guard-Projektion ist nur für V1-Terrain aktiv. Die Placement-Projektion prüft den vollständigen neuen Digest, genau einmal vorhandene bekannte Blöcke und den vollständigen rekonstruierten alten Digest. Fremde/zusätzliche Änderungen bleiben gehasht, statt versehentlich als alte Welt durchzugehen. Das alte E244-Snippet wird anschließend unverändert projiziert. `layout.rs`, `preview_building_data.rs`, `preview_world_support.rs`, Homebase-Plan und alle bestehenden geometrischen V1-Hashinputs unverändert.

**Vorhandener Altstand-Hinweis:** Der tatsächliche Layout-Quell-Digest des Baselines ist `a5bf20bb137878c57605d4d7269c70ad8fe826eb48321f840085fcb8ca0b25c2`, nicht der alte gepinnte E289-Wert `9b93709b4d545aedbc3fc52bd45ee862c16c6d9fc80316e592d23ebb4bac93692`. Bereits `0798a517` (Moduleinführung) und `155b5174` (SpatialCapIndex) haben die bisherige E289/E290-Quellprojektion außer Kraft gesetzt. Diese Arbeit erhält den **realen Baseline-Digest**, nicht einen behaupteten älteren Digest. Bereits abgelehnte historische Saves bleiben abgelehnt; diese Arbeit repariert nicht die separate historische Rezeptkompatibilität.

## Ausgeführt, isoliert, ohne Cargo/GPU

1. Mit gecachten echten `bevy_math`-/`fastnoise_lite`-Rlibs (`rustc --edition 2024 --test -O`) die tatsächlich neuen Recipe/Hilfsfunktionen aus `global_save_adapter.rs` extrahiert und gegen echte Git-Blobs `HEAD:terrain.rs`, `HEAD:preview_world_placements.rs`, `95991fd9:preview_world_placements.rs` sowie den exakt vereinbarten Dispatch-Kandidaten ausgeführt. Test `exact_identity_bytes` PASS: gleiche normalisierte alte Bytes für Export und Dispatch, CRLF-Invarianz, zusätzliche Mutation wird nicht entfernt. Der Dispatch-Kandidat ist hier ein Bytevergleich, kein produktiver Spielstart.
2. Dieselbe Harness kompiliert echtes `terrain.rs` und `biome.rs` aus dem Arbeitsbaum: `terrain_marker_exact_physical_parity` PASS, 3 Radien × 4096 gleichmäßig sphärisch verteilte Richtungen (12.288) auf Seed 42 mit exakten Bodenpositionen, Wasserklassifikation und Biome-Mix V1/V2 gleich; unterschiedliche Marker und Version 3 abgelehnt. Laufzeit 0,11 s. Temporäre EXE/Quellen entfernt.
3. Repo-Regressionen ergänzt: tatsächliche Quellprojektion und fail-closed Mutation, explizite V2-Rekonstruktion, kein Geometrie-Upgrade. Echter integrierter Cargo-Test noch offen. Isolierter Branch enthält das fremde V2-Modul absichtlich nicht; `include_bytes!` benötigt es im kombinierten Kandidaten. Der Roh-Hash ist absichtlich nur kompatibel mit der exakt abgestimmten Integration.

## Produktive Aktivierung/Restore/Koop: verbleibende Gates

- In der zentralen kanonischen `preview_world_placements::place_village` muss der exakte Marker-Dispatch nach der bestehenden Terrain-Provenienzprüfung und vor der alten Placement-Logik eingeführt werden; `return place_village_v2(layout,terrain,id).map(|p|p.buildings);` ausschließlich für Version 2. Die vorhandenen produktiven Aufrufer (Homebase, `global_decor_stream`, Objekt-Frost/Replica/Area, Peer-Support/Open-Ground, Museum) nutzen diese Funktion. Ohne Dispatch **kein V2-Profil aktivieren**. `place_village_v2` allein ist nicht das produktive Spiel; Plaza/Dekor zusätzlich in die vorhandenen Render-/Support-/Frost-/Kollisionspfade integrieren. Tatsächlich physische weitere V2-Quellen müssen im V2-Identitätsvertrag gepinnt werden, bevor sie produktiv werden.
- `product_startup.rs::selected_roles` friert aktuell `sizes.get(size)` und die freigegebenen Solo-/Host-Fingerprints ein. `planet_dir`/`role_slot_name` benutzen weiterhin nur Größe und Rolle. V2 muss in einer expliziten separaten neuen-Welt-Aktion/neuem Slot und passendem freigegebenen Profil verankert werden. Niemals einen bereits vorhandenen V1-Slot mit V2 öffnen oder löschen. `load_selected_*_checkpoint` und paged Variante prüfen bereits über den übergebenen `GlobalSaveProfile`; eine passende Größe ist nur ein Kandidat. Für Restore erst exakte gespeicherte `ForestWorldIdentity` gegen den explizit eingefrorenen V1/V2-Kandidaten prüfen und anschließend alle bestehenden Checkpoint-/Wallet-/Schema-/Ledger-Gates ausführen. Kein Ausweichen auf eine neue Welt nach Mismatch.
- `GlobalCoopAdapter` bindet tatsächlichen `selected_recipe` Marker plus Weltprofil/Frostauflösung; `global_story_wire::add_selected_layout_marker` hasht bereits `recipe.version`, Regionen-Identität ebenfalls. Neue V2-Host-/Guest-Einladungsfingerprints dürfen erst nach tatsächlichem gemeinsamen V2-World-Rebuild veröffentlicht werden. V1 Host und V2 Guest (und umgekehrt) müssen sich explizit ablehnen. V2-Joins, Host/Guest Rejoin, Objekt-ID/Frost- und Geld-Ledger-Konsistenz, Native-Placement-/Kollisionsbelege und V1 gespeicherte echte Runde in unverändertem Slot nachweisen. Keine native Abnahme behauptet.
