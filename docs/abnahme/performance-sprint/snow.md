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


## Optionaler Sichtvergleich: preview-045 (nicht Standard)

Nur für einen separat gestarteten nativen A/B-Prozess: `FOREST_SNOW_INTERIOR=preview-045` vor dem Spielstart setzen. **Unset, jeder andere Wert oder ungültiger Wert bleibt strikt** (0,15 mm / 0,008 Normalenchord). Runtime liest die Auswahl einmal pro Prozess via `OnceLock`, sodass Worker und Cache niemals gleichzeitig beide Geometrierezepturen verwenden. Der Opt-in schreibt `FOREST_SNOW_INTERIOR_MODE preview-045 positive interior only max_position_m=0.00045 max_normal_chord=0.015` in den Log. Keine Option im Save, keine neue kanonische Rezeptversion, kein automatisches Aktivieren durch Last. Zum Rückwechsel Prozess beenden, `Remove-Item Env:FOREST_SNOW_INTERIOR -ErrorAction SilentlyContinue`, neuen identischen Prozess starten. Kein globaler oder benutzerweiter Env-Wert notwendig.

Die optionale Variante verändert ausschließlich den gemeinsamen affinen Nachweis vollständig positiver mehrzelliger Innenflächen: maximal 0,45 mm Position (0,3% der 15cm Schneeschicht), Normalenchord 0,015 (<0,86°). Alle tatsächlichen Perimeter-/Stitch-/Contour-Vertizes, autoritativen Frostbytes und Clear/Covered-Fläche bleiben strikt. Der Terrain-/Support-Elevation-Nachweis bleibt 0,15 mm, UV/Moisture/Richtung/Wasserklasse unverändert, auch ursprüngliche Einzelzell-Quad-Toleranzen und Tiefenspanne bleiben unverändert. Kein gleitender Qualitätswechsel, keine größere Budget-/Mesh-Grenze. Strikt positive Innenflächen sind weiterhin Voraussetzung; keine Vereinfachung eines negativen oder gemischten Level-Sets.

Ausgeführter echter CPU-A/B `opt_in_visual_patch_repeated_small_and_overlapping_large_heat_ab` (Seed42, 2000m, dieselben zwei echten Basisdreiecke, unveränderter Frost-Snapshot, direkte cached Rust opt2 CPU ohne Cargo/GPU; Standardeinstellungen explizit mit opt-in verglichen). Erstes Fixture identisch mit vorherigem acht-Pulse-Nachweis, zweites Fixture acht überlappende echte kanonische Wärmestöße mit je 1m² geometrischer Disc und Budget 0,25m², aufgezeichnete tatsächliche paid area; partiell überlappende Offsets. CPU-Zeit nur zwei Refinement-Stages, Reihenfolge beim zweiten Basisdreieck umgekehrt, kein natives FPS-/GPU-Messergebnis.

| Fixture | Real bezahlt | Strikt → Vorschau Vertices | Strikt → Vorschau Indices | Zertifizierte Patches | Stage CPU strikt → Vorschau | Max. nachgewiesen Position / Normalenchord |
|---|---:|---:|---:|---:|---:|---:|
| small8 | 0,07884585m² | 6.519 → 6.519 (0%) | 34.602 → 34.602 (0%) | 18 → 18 | 21,205 → 21,235ms | 0,070170mm / 0,007858366 |
| large8 overlap | 1,76454282m² | 7.925 → 7.908 (-0,21%) | 43.710 → 43.608 (-0,23%) | 10 → 12 | 113,509 → 115,271ms | 0,070485mm / 0,011665825 |

Alle 1.500 bzw. 1.274 alten echten Null-/Basisrandpunkte mit bit-identischen Attributen im neuen Mesh; unveränderte Scan-Zellzahl, Projektionsmaße, Frost-Snapshot und Erdmesh, Junction Gap = 0, Crack = 0. **22/22** tatsächliche globale CPU-Regressionen im Standardmodus grün (0,60s); je ein separater realer `breath_is_below_coarse_resolution...`-Testprozess mit `preview-045` (Logmarker vorhanden) und `invalid` (kein Opt-in-Logmarker, strict fallback), beide 1/1 grün. Keine native visuelle Behauptung.

Der inkrementelle Gewinn durch die lockerere Grenze allein ist im größeren Fixture lediglich 17 Vertices / 34 Dreiecke und im kleinen Fixture null; die beobachtete CPU-Stage ist sogar geringfügig länger (ein Lauf, keine belastbare Performance-Statistik). Damit **keine Empfehlung**, die Variante als Standard zu aktivieren oder aus diesen Zahlen das Kapazitätsproblem als gelöst anzusehen. Sie ist nur ein reproduzierbarer visueller A/B-Kandidat. Für die native Abnahme denselben Build, gespeicherten Testursprung, Welt-/Seed-/Auflösung, Kameraposition, Wärmewerkzeug, Pulsfolge und Grafiksettings benutzen, Prozesse neu starten und `FOREST_SNOW_INTERIOR` im zweiten Lauf setzen. Kontur und Schnee-Schulter im direkten Sichtvergleich sowie tatsächliche Vertices/Indices/Worker-Dauer/Defer-Status/frametimes prüfen. Nur bei nachweislich substanziellem Gewinn ohne visuelle Qualitätsverschlechterung eine Änderung am Standard diskutieren. Aktuell bleibt der harte Chunk353-Engpass offen; größere Einsparung benötigt strukturell anderes Mesh-Paging oder einen separat belegten weiteren vereinfachenden Innenflächenansatz statt nur die Toleranz zu erhöhen.


## Struktureller Folgepfad: originale exakte Dreiecke als getrennte Pages (Core-API, nicht nativ aktiviert)

Weder `preview-045` noch das Erhöhen eines Zahlenlimits behebt strukturell den Chunk353-Blocker. Neuer optionaler Core-Pfad `ExactFrostPagePlan` in `global_frost_render.rs`: je **originalem statischem Basisdreieck genau eine exakte Page**; stabiler `ExactFrostPageId {chunk, original_triangle}` ausschließlich innerhalb desselben tatsächlichen `ChunkMeshSpec`/LOD und Body-Origin. Die vorhandene `GlobalFrostShell::build_with_cached_refinement`-Implementierung, Standardmodus und aktuell sichtbares Spiel sind unverändert. Kein neuer Frostzustand, keine neue Schmelzregel, kein Save-/Koop-Protokollwechsel.

### Abgrenzung und atomare Integrations-Schnittstelle

1. `ExactFrostPagePlan::new(&geometry, &terrain, &actual_frost_snapshot, nominal, &original_order, select)` validiert echte Earth-Topologie und Terrain. Verwendet dieselbe bestehende vollständige Selektionskopplung `preserve_certified_coarse_edges`; `select` hat denselben Vertrag wie `build_with_cached_refinement`: `Ok(None)` **nur** aus tatsächlicher zertifizierter Pristine-Selektion (`ResidentFrostLookup` bzw. bestehender konservativer kanonischer Schlüsselpfad), `Ok(Some(mask))` exakte Auswahl, `Err` unbekannt/deferral. Nicht volle Corner widersprechen Pristine und werden auch hier abgelehnt. Reihenfolge der originalen IDs bei kamerabedingter Umordnung stabil. Plan leiht unveränderliche Geometrie/Frost, statt Maske zu klonen; keine Aggregate-Mesh-Allokation.
2. `selected_pages()` / `unresolved_pages()` aufrufen; keine unbekannte Selection als fertig werten. `page_cell_charge(id)` liefert tatsächliche obere logische Halo-Suchzellzahl, der gleiche Count wie `refine_exact`, damit native Worker nur Pages im vorhandenen verbleibenden Budget starten. Pro `build_page(id, cell_budget)` unveränderte `MAX_REFINEMENT_CELLS=65.536`, `MAX_REFINED_VERTICES=262.144` und `MAX_REFINED_INDICES=1.572.864`; `WorkLimit`/andere Fehler behalten den vorherigen vollständigen Resident. Das ist keine neue große Gesamtallokation. Page-CPU-Payload einzeln in bestehende Bevy-Mesh-Stage hochladen (`page.mesh().to_bevy_mesh(existing_local_frame)`), dann über `into_parts()` den CPU-Mesh-Payload fallenlassen und nur authentischen `ExactFrostPageWitness` behalten; auch leeres Mesh benötigt einen tatsächlich abgeschlossenen Witness. Keine logische Fortschrittszahlung aus Render-Fläche.
3. `ExactFrostPageWitness` enthält private aus `refine_exact` gemintete Werte: originaler Source, Preservation-Maske, exakte unveränderte kanonische Halo-Tile-Zustände (nicht Hash), tatsächliche Clear/Covered-Maße, tatsächliche Scan-Zellen, Render-Payload-Count und echte indexierte Boundary-Segmente in Body-Space. `new_plan.can_retain(&witness)` prüft Profile/Seed/Origin/LOD/STITCH/Originalsource/Preservation/canonical Tile-Bytes und Corner-Tiefe; unberührte Pages behalten, geänderte oder neue Pages gezielt bauen. `page_intersects_dirty(id,dirty)` umfasst echte Schulter inkl. benachbarter Cube-Faces. Witness ist kein persistiertes Netzobjekt, nur aktuelle native GPU-Resident-Metadaten. Bei Profil-/LOD-/Reset-Wechsel sämtliche ungültigen Einträge verwerfen. Ein lokaler Worker-Snapshot kann trotz dieser Checks veraltet sein, deshalb native bestehende Frontier-/Epoch-/Ticketprüfung und tatsächlichen aktuellen Snapshot vor Publikation anwenden.
4. `finish_group(witnesses.values(), ExactFrostGroupBudget { max_pages, max_mesh_payload_bytes, max_retained_witness_bytes })` gibt erst nach exakt vollständiger gültiger Seitenauswahl einen `ExactFrostCoarseGroup`: Rest-Coarse-Mesh nur aus ausdrücklich pristine Originaldreiecken; keine deferrte/teilweise freigegebene Lücke. Jeder gemeinsam indexierte lokale exakte Rand wird segmentweise nach Position, Quell-Parameter und Orientierung geprüft (1e-7m / 1e-8 Parameter; kein quantisiertes Zusammenlegen). Wo ein selektiertes Dreieck einen pristine Coarse-Nachbarn hat, müssen vollständige Randsegmente den tatsächlich gemeinsamen ursprünglichen Coarse-Chord und seine Endpunkte lückenlos treffen. Fehlende, doppelte, stale, inkompatible oder zu große Group-Witnesses sind Fehler, nicht Freigabe. `group.outer_pages` listet **jede** selektierte äußere Quellkante zur externen Transaktionsprüfung. `witness.matches_outer_edge(edge,other,other_edge)` prüft tatsächliche 1:1 Segmentfolge über Body-Space, ggf. reversiert (passendes Profil/Seed); `witness.matches_outer_coarse_chord(edge,body0,body1)` nur bei preserviertem vollständig belegtem tatsächlichem Nachbar-Chord. Quelle/LOD/World-Ticket sowie bei komplexer Randaufteilung vollständige kompatible Nachbargruppe bleiben native Verantwortung; kein partielles GPU-Publish aus einem bloßen Core-PASS.
5. **Root-Integration:** Native `forest_snow_async`/Work-Plan/paired Prepare+Adopt/`global_streaming_render` behalten bisherige Frontier-Kompatibilität. Segment-/Page-GPU-Entities und Coarse-Rest-Mesh ausschließlich gemeinsam sichtbar schalten nach vollständigem Page- und Outer-Group-Beleg; vorläufige Assets verborgen halten, alte vollständige Residents bis dahin unverändert. Alte/new GPU-Payload, tatsächliche Engine-Asset-/Treiber-Overheads, zusätzliche CPU-Witness-Metadaten und temporären Worker-Peak vorab über den existierenden globalen VRAM/RAM-/Worker-Admission-Budgetpfad reservieren (kein Default-Cap-Upgrade). `ExactFrostGroupBudget` wird aktiv geprüft, inklusive Coarse-Payload und max. 8.192 Page-Witnesses; hier keine frei erfundene globale Resident-Kapazität. Pro Page zusätzlich begrenzte Edge-Segmente (65.536 je Quellkante), exakte Tile-Witness-Payload max. 8MiB und unveränderte Core-Mesh-Arbeitsgrenzen. Nur eine full CPU-Mesh-Page zur gleichen Zeit pro Worker im Test; Native muss dies ebenfalls gewährleisten und globale Mehrfachjobs begrenzen. Aus `mesh_payload_bytes` (32B f32 Position/Normal/UV + 4B Index) folgt nicht tatsächliche Treiberzuweisung. Einzelne GPU-Page-Entities können Draw-Calls erhöhen: messen; gegebenenfalls gebündelte GPU-Mesh-Batches mit festem Budget/Mapping separat umsetzen. Nicht hunderte Pages parallel als unbeschränkte ECS-Entitäten veröffentlichen. Keine neuen Full-Cargo-/GPU-Läufe durch dieses Arbeitspaket.

### Tatsächliche direkte Rust-CPU-Nachweise

Direkter `rustc --test -C opt-level=2 -C debuginfo=0` mit vorhandenen Bevy-0.20.1/FastNoiseLite-Abhängigkeiten; keine GPU, kein Cargo-Build. Final **24/24** `global_frost_render`-CPU-Tests grün (2,23s). `paged_exact_group_reuses_unmodified_real_halo_rejects_stale_and_budget_defers`: echtes Seed42/2000m Near-Chunk-Mesh, 32 Segmente, zwei reale räumlich getrennte 0,12m²-Pulse; jede Page einzeln byte-identisch mit der vorherigen `refine_exact`-Geometrie und exakter Coverage. `WorkLimit` bei zu kleinem Seitenbudget, fehlende Page und 1B-Gruppenbudget werden real abgelehnt. 16 exakte Pages, 29.931 Vertices / 149.682 Indices, restliche 2.032 Coarse-Dreiecke (alle 2.048 Originalflächen abgedeckt), 2.370,89542533 Clear-/168.825,18620731 Covered-Zellen² projizierte Renderfläche. Tatsächlicher Mesh-Payload 1.615.752B und exakte Witnesses 1.208.448B. Nach weiterer echter lokal begrenzter Wärmequittung und vollständig umgedrehter Triangle-Prioritätsreihenfolge: unverändert 16 IDs, **8 erhalten / 8 rekonstruiert**, alte stale Gruppe konsequent abgelehnt, 1.761.360B Payload / 1.212.032B Witness. Das Terrain bleibt bit-identisch. Kein globaler Vollmesh-Neuaufbau zur lokalen Änderung notwendig.

`paged_exact_dense_real_pulses_exceed_legacy_whole_chunk_mesh_cap`: 36 echte lokale separate Wärmepulse auf tatsächlichen Near-Basisdreiecken desselben Chunks; 4,31702965m² tatsächlich autoritativ bezahlt. Fresh-Fixture besitzt vollständige aus echten Deltas aggregierte Dirty-Keys. **288 exakte Pages, jedes lokale Seam-/Pristine-Chord-Gate bestanden**. Kein zusammengefügtes Aggregate-CPU-Mesh erstellt; jede Page einzeln gebaut, Mesh-Payload danach fallengelassen, Witness behalten. Vollständige lokale Coarse-Gruppe mit 12 tatsächlichen Outer-Page-Kanten ausdrücklich separat zu prüfen.

| Metrik | Alter unveränderter Gesamt-Cap | Tatsächliche getrennte Pages |
|---|---:|---:|
| Exakte Vertices | 262.144 | **534.788** (2,04×) |
| Exakte Indices | 1.572.864 | **2.675.652** (1,70×) |
| Größte einzelne Page | identische bisherige Einzelgrenzen | 4.941 V / 26.673 I |
| Größte gleichzeitig behaltene einzelne CPU-Mesh-Vec-Kapazität | nicht Aggregate | 917.504B (nur Vertex/Index-Vectors, nicht gesamter Scratch) |
| Potenzieller kompletter Mesh-Upload inkl. Coarse | explizites Test-Budget 64MiB | 27.871.792B |
| Exakte retained Witness-Metadaten | explizites Test-Budget 64MiB | 21.531.840B |
| Projizierte opaque Clear / Covered | echte Fläche | 42.636,01108097 / 3.038.893,45830689 Zellen² |
| CPU-Wandzeit alle 288 nacheinander (letzte Messung) | keine FPS-Messung | 1.230ms |

Die vorherige monolithische Aggregate-Cap-Regel kann diese tatsächlich vollständige Meshmenge mathematisch nicht aufnehmen. Der seitenweise Core-Pfad erfüllt alle lokalen Anforderungen **ohne** Erhöhung einer Einzelgrenze und ohne verbundenes Aggregate-CPU-Mesh; das ist ein struktureller CPU-Kapazitätsbeleg, keine native Freigabe von Chunk353 aus dem Nutzerlauf. Zusätzlich das vorhandene reale Cube-Face-Schmelzfixture über beide tatsächlichen benachbarten Chunks mit Page-Witnesses geprüft: **66 passende echte Randsegmente**, absichtlich falsche Kante zurückgewiesen, bestehender Junction 0 Hang/Crack/Mismatch, 1e-12m maximaler ursprünglicher Seam-Gap. Vollständiger Native-Publish der 12 Outer-Kanten des Dense-Fixture sowie Nutzer-Hardware-Frame-/Draw-Call-/GPU-/VRAM-/Cache-/Save-/Koop-Nachweis bleiben offen.

## 01.01.2027: Plasma-bedingte Aggregate-Cap-Regression – native opt-in visual raster

Tatsächlicher Nutzerlauf `user-test-final-ring-3959b136-20270101-003821476`,
Chunk18185, 32 Segmente: nach 60 Versuchen 776 angefordert/237 exakt,
262.188 V/1.432.848 I, 539 deferred (2 Mesh, 537 Work); anschließend
1.024 angefordert/238 exakt, erneut am bisherigen Mesh-Cap. Die gerundete
optische Schneekante wurde vom Benutzer ausdrücklich gelobt; er genehmigte
anschließend weniger Renderdreiecke. Das ist *kein* Auftrag, Frostauflösung,
Terrain/Kollision, autoritative Fläche, Zahlung, Scanner oder Save zu ändern.
Die bestehende monolithische Native-Publish-Schranke bleibt komplett aktiv;
unvollständige Kandidaten ersetzen keinen vorhandenen gültigen Resident.

**Neue isolierte visuelle Stufe:** `FOREST_SNOW_INTERIOR=adaptive-grid-8`.
Standard und historisches `preview-045` unverändert; Prozesswahl eingefroren,
keine Cache-Mischung zwischen Rezepten. Canonical `FrostSurface`, jede reale
Lower-Cell, Suchhalo und sphärische `round::Shoulder`-Rekonstruktion bleiben
in Originalauflösung. Nur die Ausgabetessellierung wird von den oft extrem
fragmentierten, gleichbyteigen Rechtecken der Originalmasken entkoppelt.
Global ausgerichtete 8-Zellen-Rasterblöcke (auf anderen Radien/Auflösungen
bis auf 4/2 verkleinert, konservative physische Diagonalgrenze ~18 cm)
verwenden echte Höhe/Normalen und opake Null-Schnittpunkte. Benachbarte
Rasterblöcke und benachbarte ausgewählte Source-Dreiecke verwenden dieselben
globalen Rasterkreuzungen und dieselbe deterministische adaptive echte
Mittelpunktprobe: Vorzeichen-/Höhendifferenzen verfeinern die gemeinsame
Kante, glatte positive/vollständig freie Kanten bleiben gröber. Tatsächliche
Quartierproben im Inneren wählen bei isolierten realen positiven/negativen
Features einen realen Fan-Anker; lokale Fan-Unterteilung bis max. zwei
Stufen fügt reale Innenpunkte hinzu ohne gemeinsame Kanten zu verändern.
2 cm ist hier **Unterteilungsschwelle der realen inneren Höhenprobe**, nicht
eine behauptete globale Hausdorff-/Höhengarantie. Winzige Features zwischen
visuellen Proben sind eine ausdrückliche visuelle LOD-Näherung; niemals als
kanonisch frei oder bezahlt zählen. Keine alpha-basierte Auflösung, keine
Terrainverformung, kein imaginärer zweiter Frostzustand.

Nicht beeinflusste Rasterblöcke mit bestehendem konservativem realen
Shoulder-Regionsbeweis werden wieder zu großen Rechtecken zusammengefasst.
Auch außerhalb des Source-Dreiecks liegende Zellen dürfen zu diesen
Rechtecken gehören: finale Geometrie wird **immer** exakt auf das echte
Source-Dreieck geclippt. Das verhindert unnötige Treppenstreifen an jedem
Diagonalen-Rasterabschnitt. Bei einem tatsächlich unrefined/pristine
Nachbardreieck bleibt der bestehende strenge Coarse-Chord-Vertrag: alle
ursprünglichen feinen Source-Kantenkreuzungen werden mit echten
kanonischen Bytes und echtem Shoulder-Sample geprüft, auch wenn sie in der
visuell gröberen Ausgabe keinen Vertex mehr benötigen. Keine Erhöhung von
`MAX_REFINED_VERTICES`, `MAX_REFINED_INDICES` oder logischem Suchbudget.

**Tatsächliche direkte isolierte CPU-Prüfungen auf aab4987f, 3/3 PASS.**
Gleiches reales unverändertes Terrain und tatsächliche `FrostSurface`-
Wärmeaktionen; direkte Module gegen vorhandene Bevy/Rust-Bibliotheken,
kein Cargo/GPU oder fremder Buildcache. Kein behaupteter Nutzer-Aim-Replay.

| Echte Probe | Strikt Vertices / Indizes | Visual Raster Vertices / Indizes | CPU-Wandzeit strikt / Raster |
|---|---:|---:|---:|
| Acht echte kleine überlappende Pulse, bezahlt 0,07884585 m² | 6.519 / 34.602 | **633 / 2.766** | 26,936 / 4,308 ms |
| Acht echte größere überlappende Partial-Pulse, bezahlt 1,99999850 m² | 7.402 / 40.881 | **899 / 4.038** | 159,327 / 40,941 ms |
| 128 reale verteilte Partial-Pulse, 1.010 tatsächlich ausgewählte Source-Dreiecke, bezahlt 4,47997771 m² | 1.398.490 / 6.585.354 | **114.537 / 413.670** | 1.983,705 / 823,422 ms |

Die Dense-Prüfung summiert separat jeweils tatsächlich erzeugte komplette
Mesh-Vertices/Indizes (keine geschätzten Werte). **91,8% weniger Vertices,
93,7% weniger Indizes; 12,2×/15,9×**, unter unveränderten ursprünglichen
262.144/1.572.864 Aggregate-Grenzen, allein im echten CPU-Fixture. 1.220
physische gemeinsame Source-Page-Seams nach bisherigem strengem
`page_same_edge`-Vertrag tatsächlich PASS; maximale Differenz der
projizierten Clear-Fläche je Dense-Dreieck 0,095501% seiner Fläche. Die
symmetrische Distanz der tatsächlichen alten/neuen Null-Kontursegmente in
den beiden lokalen A/B-Proben höchstens **8,14260 mm** (abgetastete End-
und Mittelpunkte), keine beobachteten Hang/Crack/Coincident-Mismatch.
Eigenständige tatsächliche 11cm-Micro-Melt-Wärmeprobe an der echten
Cube-Face-Seam: 17 übereinstimmende reale Randpunkte, 6 tatsächlich
intermediär getaperte, max Seam-Abweichung <1e-12 m, 0 Hang/Crack/Mismatch.
Kanonischer Frost-Snapshot und immutable Earth in beiden A/B + Dense
unverändert. Alte Simplified-Positive-Patch-Error-Zähler messen weiterhin
nur die alte Methode, **nicht** das Raster. Keine erfundene globale
Rasterfehlergarantie oder FPS-Behauptung.

Iterationen vor finaler Lösung ehrlich: rein gemeinsame positive 8-Blöcke
~2%; konservativ komplett dicht geprüfte 8-Fans ~5%; adaptive 8/4/2 dichte
Perimeter ~20–28%, langsamer; endgültiges Sparse-Raster mit weiterhin allen
Source-Unit-Kanten zunächst 786.375 V (Dense-Cap FAIL); gemeinsame
adaptive Source-Kante 287.943 V (noch über Cap); abschließende echte
Pristine-Rechteck-Zusammenfassung 114.537 V (Cap PASS). Keine dieser
verworfen langsamen Varianten wird als Standard oder Resultat geliefert.

Beleg `lc-snow-adaptive-visual-proof-20270101/proof.txt`, SHA256
`aca12d2ed8f2bb8fde8aab5f7e4ad1aaf572827ed56f45661e4d48150346cd2f`,
exakter direkter Modul-Wrapper `probe.rs`, SHA256
`a00646106809f3276ba6fc0beF88a892077dfe761895f4de834e2da80e856616`.
Rustfmt und Git-Diff-Prüfung PASS. **Offen:** echte native opt-in
Plasma-/Wiederholungs-/Lauf- und Bildprüfung am Nutzerrechner, echte
Kandidaten-/Worker-Cache-Recovery unter Fortschrittsänderungen, Shader- und
GPU-/FPS-/Speichermessung. Nicht allein aus der CPU-Kapazität eine native
Freigabe schließen. Produktionsstandard erst nach tatsächlichem Beleg.

### Exact native retry witness sharing (combined b062466a)

The preceding page-only dense fixture already fit the reduced geometry cap,
but the **actual transient monolithic retry cache** separately retained a
full cloned `Option<FrostTileState>` per triangle and halo tile. The same
real 1,010-selection/128 partial receipts fixture requires 241,568 exact
witness references: old reference rows 40 B each plus 765,952 B duplicated
mixed payload = **10,428,672 B**, mathematically exceeding the unchanged
8,388,608 B tile-witness cap even though actual new geometry fits. Only 625
unique mixed tile keys / 160,000 B actual original mixed payload exist.
Direct baseline actual `GlobalFrostShell::build_with_cached_refinement` on
`adaptive-grid-8` through 90 bounded passes: 360/1,010 exact, 3,698,688 B
tiles retained, zero Mesh deferrals, 4 new source triangles/pass. This
baseline run was intentionally stopped before the eventual memory plateau;
the actual complete witness size, not an observed cap-hit at pass90, proves
insufficient old retention capacity. No logical scan-budget increase.

The native cache now retains exact boxed 16-B `(FrostTileKey,tag)` rows:
`0` means actual absent/full, `1` means actual canonical Clear, `>=2`
references a monotonically individually identified **actual immutable mixed
byte version** at the same actual key. Mixed byte arrays are boxed once per
key+exact data version; every lookup compares the full actual current byte
array (no digest-only equality or delayed notification). Separate old versions
survive until their last retaining triangle releases them; changed bytes do
not overwrite a still-used previous version. Per-entry exact key/tag bytes
and unique mixed allocation/record/key overhead conservatively charged;
oldest later-priority entry removal decrements ownership and releases only
on the final reference, with fit recomputed after actual evictions. Source,
ordering, preserve, canonical corners, face resolution, radius, nominal
and all halo keys remain checked. Missing/invalid state never matches a
sentinel. Cache clear releases all versions. Original page output/witness
format and all geometry, clipping, shader and authority unchanged.

**Actual direct CPU monolithic convergence PASS:** same genuine full dense
fixture (1,010 selected, 4.47997771 m² paid), explicit process mode
`FOREST_SNOW_INTERIOR=adaptive-grid-8`, actual old bounded per-chunk
262,144 logical scan cells/pass, existing `resolve`/build/strict-publication
path, no enlarged limits. Pass **253**: 1,010/1,010 complete, 1,008 reused,
Work=0, Mesh=0, 114,537 retained vertices / 413,670 indices, actual
`GlobalFrostShell::to_bevy_mesh` accepted a real complete Mesh. Entire
bounded CPU retry sequence **3,597 ms**, 625 shared mixed versions,
241,568 refs ×16 B, fully charged **4,070,088 B <8,388,608 B** tile cap
(~61% less than old complete requirement). Actual independent accounting
of each entry and shared version equals retained charge. Immutable planet
source and exact canonical frost snapshot unchanged. This demonstrates
true CPU candidate completion, not a native asynchronous wall-time or
GPU/frame-rate guarantee. The remaining scheduler must continue bounded
progress through >64 passes instead of treating forward progress as a
terminal error; actual live heat invalidation/worker restart proof remains.

**Actual changed-tile/ownership regression PASS:** two distinct cached
original identities share the same real mixed bytes with refcount2;
actual second local heat pulse changes mixed state, first new resolution
rejects stale geometry, while all original bytes retained by second old
identity stay bit-exact and second `matches` rejects; second resolves fresh
identical geometry, obsolete versions reclaimed, surviving versions
refcount2. Separate exact absent-vs-Clear sentinel tag test confirms
separate tags, no pooled byte payload. Releasing first/last owner returns
all pool/accounted payload to zero; normal clear remains zero.

Direct cached CPU fixture links actual modules, no Cargo/GPU. Explicit
ignored dense process-mode regression plus normal version/lifetime test
both Exit0 on candidate (initial baseline intentionally fails its completion
assertion at 90 passes). Local proof hashes:
`retry-baseline.txt` SHA256 `2be16120678a8df1c348ac445582c0c68da051b6cc75b753b33a299315514dbf`;
`retry-shared.txt` SHA256 `0b5f432d62ad30f2c884ba1957a092e002505850c44aa54c42d1f5846a039f47`;
`shared-version.txt` SHA256 `163ecb9ed37183b2e1f0054db32f644d13de5c5fccd132c3260388f291a18cbc`.
Rustfmt/Git-diff PASS. Actual native dynamic Plasma user-location proof
remains the required gate; no shipping/default change.

### Actual cross-chunk Plasma seam – source-grade paired proof (d7fe5be8)

Actual native 01.01.2027 dynamic Plasma test was already significantly
improved visually (0 blank frames / 2,686 gameplay frames) but Recover
remained blocked after the real 49.99824704379479 m² receipt: Neighbor only
on 18186 original triangles 1811/1819 (60/62) and 18185 1903/1911 (18/20),
no Mesh or Work deferrals. The actual compact Medium V2 seed42 CPU replay
uses the exact recorded body contact `(794.2440541120263,
946.5815486458703,-1583.691313709274)`, actual configured Plasma radius
3.9894228 f32, budget50, exact actual `FrostSurface` receipt
49.998247043794791 m² (matching native). Actual origin IDs and outer source
mask `[false,false,true]` reproduced all four Neighbor deferrals. Their
actual source-corner bytes: 18186/1811 `[255,0,0]`, 18186/1819 `[0,0,255]`,
18185/1903 `[255,255,0]`, 18185/1911 `[0,255,255]`. **All four actual
preserved CA edge endpoints are genuinely 255↔0.** There is no safe
source-only taper onto the current corner chord while the opposite old
full resident still exists. Do not waive the preserved-edge guard or claim
an incomplete mixed contour current; an atomic two-sided native publication
of current exact candidates is necessary here.

New owned `GlobalFrostOuterSeam` witness from a complete
`GlobalFrostShell::outer_seam_witness(&geometry, edge)` is pure proof,
not publication authority. It uses actual original Earth edge vertices,
actual indexed snow boundary segments only (not unindexed unused vertices),
parameterized by the actual straight source support chord of each original
segment. `matches_neighbor(&other)` verifies reciprocal actual chunk/edge,
profile terms, actual shared source geometry/orientation and union of all
actual indexed snow/clear intervals. The physical piecewise polyline must
agree at both ends of each common interval within existing 1e-7 m tolerance;
different subdivisions are permitted **only if they represent the same
physical chord**, not as a tolerance relaxation. Unknown, incomplete,
foreign, folded/overlapping or mismatched coverage is rejected. Native
caller computes witness from the actual shell after real selected water
lift/filter, before Bevy mesh conversion, and must bind both to the same
current frozen frontier, asset/geometry/profile request and existing atomic
publication gate. Neither this source nor a CPU pair can release the
native gate by itself.

The first actual paired replay opened the reciprocal UMin/UMax edge on both
sides, completed local candidates but correctly failed physical seam match:
untouched full segments used a true displaced interpolated-normal refined
vertex against the adjacent original straight coarse chord. Correct only
an actual fully frozen source-edge sample with actual raw byte255,
actual displayed height1 **and both current real endpoint bytes255** onto
the exact existing full coarse chord, even when a different interval on the
common edge was opened for the paired transaction. This preserves only
provably already-full samples (monotonic unchanged full endpoints); never
turn any actual partial/clear byte or shoulder into full snow. Actual mixed
edges and ordinary preserved coarse guard unchanged. No added artificial
seam collar or changed canonical frost/progress/collision.

**Actual direct CPU paired proof PASS** on original same local native
receipt, full real monolithic cached `GlobalFrostShell` candidates,
`adaptive-grid-8` process mode: open only the reciprocal shared UMin/UMax
side in both actual chunks, all other outer edge guards unchanged; actual
ResidentFrostLookup selection same 62 and 20 as native.

- 18186: 62/62 exact, pass16, 9,637 actual vertices / 41,889 indices.
- 18185: 20/20 exact, pass5, 5,214 actual vertices / 23,763 indices.
- Real shared indexed outer seam **81 vs 63 differently subdivided segments**,
  both reciprocal `matches_neighbor` PASS. Intentionally stale prior full
  neighbor rejected; deliberately moved +1 cm actual candidate edge point
  rejected. Same actual compact canonical snapshot unchanged. Actual local
  pair CPU proof ~1.91 s; no native FPS/atomic publication claim.

The already-existing adaptive-grid regressions were rerun against exactly
this source: **3/3 PASS**, genuine small/large A/B counts unchanged
633/2,766 and 899/4,038, max observed contour distance 8.15 mm, cube seam
17 matching actual points/6 tapered, 0 hang/crack/mismatch, Dense 1,010
selected 114,537 V/413,670 I unchanged, all 1,220 actual shared source
page seams pass. The original strict replay still detects genuine mixed
external edge failure until paired current source is authorized.

Local direct cached Rust actual module proof (no Cargo/GPU):
`plasma-neighbor-baseline.txt` SHA256 `01a6094b336d68c1ed33e7a35f9b16fd7233c340cf1b9ad1f6edfcc4e97f82fe`;
`plasma-neighbor-pair.txt` SHA256 `07d28b66b89f57c5e626ef6f7db103f5d5503c835fceB1fd36b8ab06d63b2657`;
`plasma-neighbor-regression.txt` SHA256 `ed5c344fcb2d388a15c4961e072232a2b41a649839481cf37f080dfa143b8eec`.
Rustfmt/Git-diff PASS. **Remaining native gate:** central active dirty
neighbor group (same current request/frontier, all reciprocal witnesses,
fully ready actual assets, atomic paired install/old resident retirement),
then real repeated Plasma Recover/movement/visual proof. No source-only
waiver, no shipping/default change.


### 2027-01-01: continuous-fire reissue and exact local tile witnesses

The actual user Lava Gun recording and its native **stderr** log show repeated
terrain rebuild frontiers on chunk 18185. Every captured failed candidate
recovered within a bounded retry series; the reported deferrals were Work,
not Neighbor, Mesh or Complexity. At frontiers 24–43: 110 requested exact
triangles, 98–106 complete initially, 4–12 Work deferrals, 94–102 reused;
physical output had about 30k–34k vertices and 130k–150k indices. At frontiers
35–36 `scene_wait_drop` also appears. This is not a permanent contour cap or
an admissible reason to disable the whole world while the newest mesh is being
computed. The existing strict candidate completeness and actual prior
resident contract remain essential; the native presentation/physical gate is
a separately coordinated repair.

This source patch narrows only **cache invalidation**, not the exact canonical
search, hard cell/mesh/cache budgets, visual grid, area or seam requirement.
The original whole-tile immutable equality remains the cheap fast path. For
fine triangles whose padded search is strictly within one cube chart, a
changed boundary tile can be retained iff every canonical byte *inside* the
actual padded search rectangle is still identical. The rectangular depth
partition and shoulder kernel read exactly that region; direct source-edge
queries are within its convex triangle plus conservative padding. The cache
already checks original Earth geometry, source corner canonical bytes and
preserve-chord flags. Across cube seams, or for coarse profiles, the previous
conservative whole-tile witness still applies. No digest alone, stale tile
state, altered authority, or fake ready row is used; shared full-byte memory
and the 8 MiB admission bound are unchanged. This may avoid needless fresh
work from a nearby continuous pulse inside the same tile but outside the
triangle's actual read footprint; native timing/deferral reduction remains
unmeasured.

`fine_single_chart_cache_reuses_only_exact_unchanged_boundary_tile_rows`
uses actual single-cell heat receipts in both legacy and compact canonical
storage. It compares retained and independently recomputed geometry and area
on absent-to-mixed and mixed-to-mixed outside-byte changes to the same tile;
a change inside the read footprint must invalidate both caches even at zero
remaining scan budget. The focused regression is supplied, not yet executed.
Rustfmt syntax/format and Git diff checks passed; the central combined Rust
and all-tool native acceptance gates remain open.

## 2027-01-01: actual user hang and bounded visual fallback (E353/E247)

**Status: opt-in native regression evidence, not release acceptance.** The manual 2fd4e4f0 playtest rejected GPU packed-road tint on chunks 18186, 18242 and 18241. After a real ground receipt, the previous CPU contour path requested 762 exact source triangles (initially 13 ready), then produced 263,228 vertices / 1,429,920 indices with 211 deferred; last log at 20:57:13 CET, user reported a crash. Logs establish prior fallback blockage, not a confirmed OS fatal exception.

Bounded visual lattice is intentionally approximate (hard 32,768 triangles / 98,304 vertices; measured Near rows 30,720 vertices and at most 98,304 indices). It is separately marked `simple_visual=true` / exact false; canonical frost, receipt and payout authority unchanged. Road GPU tint and straight merged top closure are experimental. A GPU run may genuinely release to CPU.

CPU targeted tests at source 83d4ceef: 2 passed, 0 failed (large real thaw and reciprocal cube edge). No change to production code between 78ba93cb and 47df25ba, only proof harness; first build Exit0 402.078s executable SHA256 `9e672e1cb7a4099469b3c05e6dab86970ddabc46871599d0c3a6ddd1d4148858`; second Exit0 390.285s SHA256 `b8921150daadcff87408022cac14a63b31128e0492ea19578262f7d9763cb898`. QA asset manifests `85e45d6273be173d55d116615614816ccd0de9cfe3555a5264b3ced117cbf942` / `c3320f7d5cd40dfbc332418d6ae7fccd0705ffdb37440de56770220f0d2a6995`, respective 1,124 verified rows and fresh private 500k slots.

| Actual native test | Positive receipts | Real area m² | Worst measured frame gap ms | Blank frames | Verdict |
|---|---:|---:|---:|---:|---|
| CPU bounded, Plasma | 4 | 1061.450 | 70.42 | 0 | PASS |
| GPU enabled, Plasma with bounded fallback | 4 | 1061.494 | 52.47 | 0 | PASS |
| CPU bounded, Lava | 23 | 15.562 | 37.01 | 0 | PASS |
| GPU enabled, Lava with bounded fallback | 23 | 15.558 | 36.11 | 0 | PASS |
| GPU capacity loss followed by bounded fallback | 59 | 70.142 | 37.09 | 0 | PASS |

All five terminal guards and actual process Exit0. Road pair actual 18241/18242, direct route and genuine canonical receipts. Road GPU Lava captured real acknowledged tint owner at 18242/source11/token6; both later published bounded CPU rows, not GPU-only success. The capacity test activated true two-slot GPU before source0, actually revoked at source56 due retained simple edge run cap (native stderr), recovered same CPU lease owner and debt, then accepted 3 further positive receipts through source59/frontier60. Bounded row publish 42 ms after revoke (log timestamp difference, not monitor presentation latency); post-release ordinary motion 0.101m and look 0.0557 rad with unchanged area/source; 59 receipts, 70.142m², 37.09ms worst measured interval, 0 blank, actual before/after/final screenshots. Strict GPU-only comparison intentionally false; no equal-work FPS or full release claim.

Visual review: actual Plasma and both Lava after screenshots inspected. Coarse fallback is visibly angular and can underrepresent tiny holes/edges; does not yet meet final cozy visual criteria. Retain the old exact default and keep the new path opt-in, no shipping/Coop or full world approval. Remaining: bounded wall modeling with less angular visual fallback, broader load and saved/rejoin pair verification, all tool/object/water/vehicle checks, equivalent admitted-intent GPU/CPU comparison.

### Evidence index (local QA run basenames, SHA256)

- `road-walk-pair-snow-regression-78ba93cb-cpu-plasma-1-20270101-213131316477`: native.log `7012beb216996f324cd0b5c8e4fd64e6930c394f42cbbaf9e95bee178dfb9b00`; native-err.log `c6edea754630dcb4b705410781f86c1832df5566f7286937bca24eb1d9292e5b`; heat-timing.tsv `9ee6a02b08d6eb81bcfeee85e7e056d015ea79ae12a4eabbb7c7c723b3808fab`; `heat-001981-road-pair-after.png` `ec39522297dfcfbbaf13db2da83a25265d4bb196b3d03cde972af333c23218e0`.
- `road-walk-pair-snow-regression-78ba93cb-gpu-plasma-2-20270101-213213334336`: native.log `756c26ccbdb7e51415da4829fa5a86d2f0d94226df0ce134edc75a77c1acf6bf`; native-err.log `eb5f2d0f41cc2b9cba194cf9fb173f8787d6308c88ce49a716ddd28acf868fe5`; heat-timing.tsv `b98871891260cacf515b208dd3dddcefec43f2e0a0e374535c96c85a2a831849`; `heat-001818-road-pair-after.png` `9adafa124186c29af962eec6bc526ea28c6d725794623438e1dd09e5d0fa3fe9`.
- `road-walk-pair-snow-regression-47df25ba-cpu-lava-1-20270101-214535554073`: native.log `3990a50d1791ea507746f46fd559e1edaf6227e8f82161a797d92e671013e1e9`; native-err.log `53470ca7dc4872829ac81a82fe74689a0480b6d5448dbcc704a190bb13f06665`; heat-timing.tsv `52c2bf2ecf4fb9a7abd6a4ae97fb47f50b8aa3a6fa059d1b34d5e485c9f72223`; `heat-001948-road-pair-after.png` `64c707cfbdd118e8002cf9e19e3d83fdb845d7a42a42cc3b3328543100b49905`.
- `road-walk-pair-snow-regression-47df25ba-gpu-lava-2-20270101-214619904921`: native.log `41ed0f3ab817d30c9a0ebde10b63de095a43aa82eb3f837bac58acda754bbb71`; native-err.log `4f145f44247963ac2c3b87e3a7369e6a812f7ab9fa1e6083614165623f0e6fec`; heat-timing.tsv `c58347b1bf63661eb8f022fe4cb2e545e537bad5bd8240fe667f336276895293`; `heat-002056-road-pair-after.png` `d1385c9a6d31d41e0694a60c7cbaf1524fe4c459533580b2772f0fe999dc1d4f`.
- `road-walk-capacity-recovery-47df25ba-simple-1-20270101-214702281981`: native.log `68ed9838fd2d9ff1bdf460d4ea8015ad9528d863a047810ada01e5c33c7f7775`; native-err.log `df4777b139bd9ca4763ad82b2b6993a640bde00fe6bb60eceac20258553ac1a5`; heat-timing.tsv `57e801d180743c6f96ffe380638040fcab31fd159a7e72fb351327c779995e67`; `heat-004304-heightfield-active-after.png` `4567e79669c91e93ac6e297f13dfc50f8f5fcee886cb15d5b09cc25218ad5a91`.

Earlier rejected attempts kept as failures: initial launcher lacked required private road-walk prefix; previous Lava route found only two genuine targets before heat; old strict GPU sweep correctly rejected after capacity revocation (not a balanced FPS run). Revised proof screens both sides, requires real overlapping anchors, positive receipts across time and genuine post-release fallback.
