# PERF-SNOW-CORE — opake Schneekante mit weniger Arbeit

Ausgang: integrierter Nutzer-Playtest `e5fc3eb2`, RTX 2070 SUPER / Ryzen 9 3900X. Chunk353 hatte bei 24 exakten Basisdreiecken 90.464 Vertices und 497.097 Indices (165.699 Dreiecke); die letzten drei Wiederholungen erstreckten sich über rund vier Sekunden. Das ist Mesh-/Pipeline-Evidenz, **keine gemessene Framerate**. Nutzer hat Schneestil ausdrücklich bestätigt: keine Änderung an Schmelzverhalten, opaken Kanten, Dicke, Erde oder sichtbarer Silhouette.

## Kandidat

Nur `global_frost_render.rs` geändert.

- Die ursprünglichen identischen Tiefenrechtecke bleiben exakt: ein autoritativer Tile-Zugriff pro geschnittenem Tile-Zeilenabschnitt; fehlendes Tile = Vollfrost, Clear = 0, Mixed = exakte Zeilenbytes. Gleichwertige Runs werden auch über Tile-Grenzen verbunden. Die bisherige logische Zellbudget-Abrechnung bleibt unverändert.
- Sphärischer Träger: Die normierte positive Hülle der vier Chart-Ecken ist das Rechteck. Das Skalarprodukt zum Mittelpunkt ist >= Minimum der vier Eckprodukte (alle positiv). Der maximale Sehnenabstand wird damit bereits durch die vier Ecken begrenzt; Radius des unveränderten Kernels + numerischer 10-nm-Puffer reichen. Kein pauschales 2x des Rechteckradius mehr. Vollfrost-Rechtecke ohne überlappende Kernel werden nicht unnötig fein geteilt.
- Pro exakter Basisfläche lokaler, beschränkter Cache für **bit-identische** Chartpunkte; keine quantisierte Schlüssel, kein persistenter Frostklon. Maximal 131.072 Samples, danach unveränderte Berechnung ohne Cache. Pristine Rechtecke müssen nach zertifiziertem Träger-Ausschluss den Schulterkernel nicht auswerten.
- Vollständig positive Fans erzeugen jede Randprobe und den Mittelpunkt einmal statt erneut je Dreieck. Keine Änderung der Randsegmente, Winding, Nachbarschaftsprüfung oder Flächenbilanz.
- Eine vollständig positive Vierpunktfläche kann den inneren Mittelpunkt auslassen (4 statt 5 Vertices; 2 statt 4 Dreiecke), nur wenn er auf der Ersatzdiagonale liegt, Positionsabweichung <=0,15 mm, Normalenchord <=0,008 (<0,5 Grad), Tiefenspanne <=5%, gleiche Wasserklasse, sehr kleine UV-/Moisture-/Support-Abweichung. Jeder Nullkreuzungsfall läuft unverändert durch den ursprünglichen Fan-Clip. Keine Änderung der autoritativen Frostbytes, Wärmefläche, Auszahlung, Saves oder Koop. Bestehende exakte Kantenstichpunkte bleiben erhalten.

## Prüfung und verbleibende Gates

Statisch: Rustfmt-Parser mit Rust 2024 und `git diff --check` erfolgreich. Kein Cargo-/GPU-Build in diesem isolierten Arbeitspaket (Ressourcenvorgabe); zentraler Build noch erforderlich.

- `tile_row_partition_matches_individual_canonical_cell_reads`: altes Per-Zelle-Verfahren gegen neue Tile-Zeilen, 8192 legacy, fein legacy und kompakt, large kompakt, pristine und zwei echte Schmelzstufen; Rechteckliste muss exakt gleich sein.
- `positive_quad_removes_a_submillimetre_center_but_never_a_zero_crossing`: definierter flacher 0,06-mm-Mittelpunkt; alte Toleranz verwirft, neue ergibt exakt 4 Randvertices/2 Dreiecke; negative Eckprobe muss weiterhin verworfen werden.
- `exact_bevel_preserves_area_and_earth_and_has_intermediate_normal_thickness`: echte 11-cm-Schmelzstelle, vorherige und neue Quad-Toleranz, identisches abgedecktes/entferntes Projektionsmaß, keine zusätzliche Geometrie, bestehender Junction-/Erd-/Kanon-Nachweis. Ausgabe GLOBAL_BEVEL_PERF protokolliert tatsächliche Counts und Fehlergrenzen, sobald zentral ausgeführt.
- Bestehende Seam-, Loch-, Bounded-Recovery-, Cache- und Coarse-Neighbor-Tests ausführen.
- Nativer Vergleich gleicher Kamera und identischer tatsächlicher Melt-Aktion auf gleicher Hardware: FPS / p50/p95/p99 Framezeit, Arbeitsversuche, exakte/angeforderte Dreiecke, Mesh-Vertices/Indices und Sichtvergleich der opaken Schneekante. Kein Profilwechsel zwischen A/B ohne getrennten Buildvergleich. Tatsächliche GPU-/CPU-Entlastung noch nicht gemessen; kein Abnahme-PASS.

Falls Mesh-Neuaufbau weiterhin den Hauptthread blockiert, ist das nächste separate Paket ein vollständig autoritätsneutraler Background-Job mit atomarem Publish kompletter kompatibler Nachbargruppen und Revisionstest; keine zusätzliche Parallel-Implementierung in diesem Paket.
