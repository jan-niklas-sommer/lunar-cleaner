# E244 – globale Routen, feste Erdstützflächen und Dorfzugang (CPU)

Stand: 28.12.2026, isolierter Kernteam-Zweig `feature/core-next-routes`.

## Befunde und Fixes

- Bisher prüfte die lokale Layoutprojektion Seed, Radius und einzelne Dorf-Erdhöhen. Eine ausschließliche Änderung der Feuchteparameter behält exakt dieselben Erdpositionen, verletzt jedoch den gespeicherten Ökologie-/Wasservertrag. `ForestLayout::matches_terrain(terrain)` vergleicht jetzt den vollständigen eingefrorenen `ForestTerrainSettings`-Satz; `LocalLayout::matches_layout(layout)` speichert und prüft dieselbe Identität. `project_patch`, `build_roads` und lokale Abstandsabfragen verweigern fremde Profile statt scheinbar leerer Vegetation oder falscher Straßen.
- `build_roads` validiert die Auswahl aus `LocalRoad` gegen die persistente Segment-ID, Originalbreite, Art und exakte Kugel-Mittelachse. Doppelte IDs, falsche Breiten, verschobene Mittellinien und fremde Profile werden fail-closed abgewiesen. Keine neue Straßenerzeugung und keine Änderung an `FOREST_LAYOUT_VERSION`, Weltseed, stabilen IDs, Kurs oder Spielwerten.
- Die vorhandene Stützhöhen-Assertion war versehentlich als Bestandteil eines Kommentars mit literalen Backtick-n-Zeichen deaktiviert. Sie ist wieder aktiv und prüft reale Dreiecksschwerpunkte auf festen Erdsupport (4–60 mm Darstellungsabstand). Die Stärken-/Höhenwerte wurden nicht angepasst.
- `ForestLayout::road_by_id` und `road_proximity` prüfen eine konkrete persistente Straßen-ID auch an Kreuzungen ohne Nächstgelegenen-Tie. `WorldSupport::load_for_layout(terrain, layout, village)` prüft den eingefrorenen Weltvertrag, den Dorfanker und das tatsächliche Ende jedes authored Eingangswegs auf dessen Straßensegment vor atomarer Aktivierung. Fehler lassen bereits geladenen Support bestehen; auch die bisherige `load`-API verwirft nicht-finite Fundamente, defekte oder nasse Eingangsrouten.

## Gemessene CPU-Belege

Echte ForestSurfaceV1-Welten, Radius 2.000 m, unveränderter Layoutvertrag, Seeds 42 / 95 / 237:

| Seed | Dörfer | Segmente | Landstraßen | Fußpfade | Würfelnaht-Segmente | Max. geprüfte Längssteigung | Wohnungen / Nebengebäude |
|---|---:|---:|---:|---:|---:|---:|---:|
| 42 | 24 | 952 | 822 | 130 | 23 | 13,27° | 72 / 24 |
| 95 | 24 | 966 | 861 | 105 | 17 | 13,66° | 72 / 24 |
| 237 | 24 | 912 | 831 | 81 | 19 | 13,65° | 72 / 24 |

- Alle 72 Dorfanker über den echten Graphen erreichbar, alle sechs Würfelseiten besetzt und jeweils eine nahe antipodale Paarung. Render- und Query-Recenter reproduzieren stabile IDs, Originalbreite und UV-Station; Quellen auch an Pol/Naht korrekt. Eine am Gegenglobus liegende Originalstraße erscheint nicht doppelt im Lokalpatch.
- Acht tatsächliche lokale Straßenmesh-Prüfungen (Startdorf, Kreuzung, Cube-Seam und Recenter) mit zusammen 8.793 korridorinneren Mittellinien-/70-%-Schulterpunkten im Schritt <=0,75 m. Alle Punkte durch die echten Bevy-Dreiecke abgedeckt und trocken. Maximale gemessene Oberflächensteigung der Render-Vertices/-Schwerpunkte 14,33° < 18°; echter Dreiecksschwerpunktabstand zur unveränderten Erde 6,01–53,93 mm. Keine abgewiesenen nassen Dreiecke und offene Meshkanten nur am Korridor-/Streaming-Rand. Größte Einzelprobe Seed42 Homepatch: 23.615 Straßendreiecke.
- Alle 288 Original-Gebäude haben getrennte, trockene Fundamente und nachverfolgbare, kollisionsfreie Zugänge von ihrer Straße durch authored Portal/Stufen zum Innenziel (0,05 m Walkable-Support-Sampling). Maximaler tatsächlicher radialer Schritt 0,227067 m < 0,25 m native Spielergrenze, 0 Fehler; Resident-Unload/Reload behält Rahmen, Stufen und stabile IDs bei. Fehlerfälle (fremde Straße, NaN-Fundament, gleiche Seed/Radien mit fremdem Feuchteprofil) lassen bereits aktive Siedlung unverändert.
- 37/37 CPU-Tests grün in `examples/forest_planet_layout_cpu.rs`, fokussiert aus dem bestehenden Bevy/Rust-Cache direkt mit `rustc --test` gelinkt; 52,91 s für die Testausführung. Keine neue GPU-Sitzung, keine Performance- oder visuelle Endabnahme behauptet.

Regulärer Projekt-Einstieg zur Wiederholung: `cargo test --locked --offline --example forest_planet_layout_cpu -- --nocapture --test-threads=3` (den bestehenden gemeinsamen Target-Cache nutzen).

## Adapter-Handover (Kernteam/Doti/Decor)

- Vor Erstellen eines Projekts/Residentensets `layout.matches_terrain(&terrain)`; vor Mesh-/Dekogeneration `local.matches_layout(&layout)`. Der Decor-Quellpfad `place_village` ist separat reserviert und soll dieselbe Identitätsprüfung verwenden (statt nur Seed/Radius/Anchorhöhe).
- `layout.road_proximity(building.road, endpoint)` gibt für genau das stabile Originalsegment `RoadProximity` (Mittelachsenabstand/Breite/Art/ID) zurück; `road_near` bleibt die allgemeine, nächste Korridorabfrage.
- Beim Aktivieren der tatsächlichen residenten Dorf-Collision `support.load_for_layout(&terrain, &layout, &village)` statt der alten `load`-Signatur einsetzen. Die bestehende Kollisions-/Supportgeometrie, Rahmen und authored Stufen bleiben unverändert. Diese Adapterintegration ist exklusiv bei den zuständigen Globalbeispiel-/Decor-Bearbeitern und wurde hier nicht editiert.
- Offenes E244-Gate: native Kugel-Integration mit echter neuer Dekoregistrierung, sichtbare Routen/Fundamente und Hin-/Rückgang am sichtbaren Portal, keine CPU-Ersatzabnahme. E277 Homebase-Collider bleibt eigener Auftrag. Keine Alt-Volume-Tickets angefasst.
