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


## Wave 2 Folge: adaptive positive Innenflächen unter unveränderter Toleranz

Tatsächlicher Fehler beim Nutzerlauf `7613b688`, Log `user-perf-wave2-500k-7613b688-20261231-194053472/game-err.log`, UTC 18:42:25.888582 / 18:42:26.688430: Chunk353, 32 Segmente, Frontier 26, 78 angefordert, 71 exakt, 7 deferred (Mesh 2: 288/349, Work 5: 409/290/291/350/351), 262.061 Vertices und 1.453.380 Indices; 69 wiederverwendet, Arbeitsbudget erschöpft. Worker-Versuche 181–213 ms, Cache 31.937.156 Bytes. Das ist realer Kapazitäts-/Pipelinebefund, aber keine exakte Replay-Eingabe und keine FPS-Messung. Die atomare Veröffentlichung verweigert unvollständiges Mesh weiter; kein falsches 100%, keine zusätzliche transparente Fläche.

Die vorherigen bit-exakten Vertex-/Achsen-Internings und positiven Quad-Vereinfachungen bleiben. Neuer Pfad nur bei einem vollständig innerhalb derselben Basisfläche liegenden, gleich kanonisch tiefen Rechteck von 3–16 Zellen je Seite (mindestens 16 Zellen), das ansonsten tatsächlich weiter unterteilt würde. Stützwerte an sämtlichen alten Integer-Gitterpunkten und möglichen binären Teilflächen-Mittelpunkten sowie neuem Mittelpunkt werden über den bestehenden Schulterkernel und unveränderte `fine_surface_vertex`-Berechnung geprüft. Jeder muss auf der positiven Seite liegen; jeder äußere ganzzahlige Stitch-Punkt muss exakt und mit seinen Originalattributen enthalten bleiben. Keine Annahme aus bloßen Eckstichproben: auch innen liegende negative Werte, nichtrechteckige Flächen, Wasserklassenwechsel, starke Krümmung oder Attributabweichungen verwerfen den Kandidaten und behalten Original-Unterteilung bei.

Eine gemeinsame affine Referenz für Position, Normalen, Richtung, UV, Support-Elevation und Moisture wird durch drei tatsächlich geprüfte Eckpunkte aufgespannt. Jedes alte/neue Mesh-Vertex muss innerhalb **halber** bisheriger Attributtoleranzen zu dieser Referenz liegen. Auf beiden stückweise linear interpolierten Chart-Meshes gilt dieselbe Schranke über jedes Dreieck (Konvexität); durch Dreiecksungleichung bleibt Alt-vs-Neu überall unter 0,15 mm Position, 0,008 Normalenchord, 1e-9 Richtungsdifferenz, 5e-7 UV, 0,15 mm Support-Elevation und 1e-6 Moisture. Alle Wasserklassen gleich. Die Produktion lädt exakt dieselben Positions-, Normalen- und UV-Attribute; keine Material-/Shader-Änderung. Das ist ein konservativer geometrischer Abweichungsnachweis, kein behaupteter pixelidentischer Screenshot. Sämtliche Randsegmente bleiben erhalten, kein neues T-Junction/GPU-LOD-Popping. Die einzigen entfernten Vertices liegen im vollständig opaken Inneren; Zero-Crossings bleiben im alten Clip-Pfad. `simplified_positive_patches` zählt neue Blöcke separat. Keine Erhöhung eines Hard-Caps, keine Änderung von FrostSurface, Wärmebilanz, Schneedicke, Save/Koop oder Cache-Gültigkeit.

**Ausgeführte direkte CPU-Belege:** tatsächliche Rust-Quellen mit vorhandenen Bevy-0.20.1/FastNoiseLite-Abhängigkeiten; `rustc --test -C opt-level=2 -C debuginfo=0`, kein neues Cargo-/GPU-Build. 21/21 `global_frost_render`-Tests grün (0,25 s im zweiten Durchlauf), inklusive Cache-Invalidation, bounded retry, tatsächlichem Cube-/Chunk-Seam, opaque strict publication und neuem A/B `repeated_real_heat_adaptive_interior_patch_keeps_exact_contour_and_seams`. Acht reale feste `apply_budgeted_disc`-Pulse auf demselben kanonischen Seed42-2000m-FrostSurface, zwei tatsächliche Basisdreiecke, 0,07884585 m² autoritativ; Original-Stand als identische Quad-Toleranz ohne neuen Patch-Pfad.

| Metrik | Original ohne Patch | Neuer Pfad | Änderung |
|---|---:|---:|---:|
| Vertices | 6.687 | 6.519 | -168 / -2,51% |
| Indices | 35.610 | 34.602 | -1.008 / -2,83% |
| Dreiecke | 11.870 | 11.534 | -336 / -2,83% |
| Neue zertifizierte Innenblöcke | 0 | 18 | +18 |
| Crack-/Mismatch-Witness | 0 | 0 | gleich |
| Maximaler Seam-Gap | 0,000000000 m | 0,000000000 m | gleich |

Projizierte Clear/Covered-Fläche identisch innerhalb 1e-5 Zellen², jeder ursprüngliche Null-Konturpunkt weiterhin mit bit-identischen vollständigen Attributen vorhanden, statisches Earth-Mesh und autoritativer Frost-Snapshot exakt unverändert, identische Scan-Budget-Abrechnung. Bestehender echter Cube-Seam-Test meldet max_error_m=0,000000000001 (1e-12 m), gemeinsamer Chunk-LOD-Seam 0 m. Die kleinen CPU-Runden messen bewusst keine Ingame-Frametime; nicht aus dem CGU-/Test-Elapsed auf echte Frames schließen.

**Restgate:** Die gemessene Verbesserung ist unter der strikten bestehenden Toleranz bewusst begrenzt; daraus folgt ausdrücklich **nicht**, dass Chunk353 mit 78 angeforderten exakten Bereichen nun vollständig veröffentlicht wird. Nutzer-Video-Effekt und tatsächlicher A/B-Frame-/GPU-/Speicher-/Workervergleich im belasteten Spiel bleiben ausstehend. Falls im echten Kandidaten weiterhin Mesh-/Work-Blockaden auftreten, braucht es eine separat abgestimmte seitenweise begrenzte Mesh-/Cache-Verarbeitung mit atomarem Publish aller tatsächlich exakten Nachbarbereiche, oder streng kontrollierte visuelle LOD-Toleranzen mit nativer Vorher/Nachher-Abnahme. Kein blindes Limit-Upgrade und keine Entschärfung des strikten Contour-Gates.
