# E343: Lokaler Straßenindex für die Farbe der Schneedecke

**Umfang:** Optimierung des tatsächlichen Straßenabstands in `build_snow_candidate`.
Kein neuer Mesher, kein anderer Straßenverlauf, keine Änderung an Reibung, Frost,
Flächen, Geld, Spielstand oder Replikation. Die Optimierung allein ist weder die
Erklärung für den beobachteten Ruckler noch eine Abnahme von E343.

## Änderung am heißen Pfad

Der Stand `90e36bf5` fragt für einen straßennahen Chunk sowie jeden ausgegebenen
Schneevertex die komplette Liste der Straßen ab. Der Chunk-Test bleibt unverändert.
Nur bei positivem Ergebnis wird ein kurzlebiger `RoadsInCap` für genau diesen Chunk
und den vorhandenen 0,45-m-Farbrand erzeugt. Er hält Indizes auf die unveränderten
Straßen und die pro Straße bereits ausgewertete Dot-Grenze. Vertexanfragen erzeugen
keine Allokationen. Nach dem Chunk-Build wird die Liste freigegeben. Keine
Invalidierungslogik, kein Zustand über Weltgeneration, Radius- oder LOD-Wechsel.

**Konservativer Filter:** Für Einheitsrichtungen gilt: Winkel a entspricht einer
Sehne c(a)=2 sin(a/2). Die Sehnenentfernung zwischen Chunkzentrum und Straßenzentrum
darf höchstens Chunksehne + Straßensehne + numerischer Spielraum sein, sonst ist
die Straße nach Dreiecksungleichung für jeden Vertex im Chunk ausgeschlossen.
Die Straßensehne enthält die halbe Bogenlänge, tatsächliche Straßenhalbbreite
und den Datenrand. Die alte Punktabfrage erlaubt 1e-12 im Skalarprodukt;
das entspricht im ungünstigsten Fall höchstens sqrt(2e-12) zusätzlicher
Sehnenlänge, zuzüglich Rundung der Normalisierung. 2e-6 dimensionslos deckt
beides konservativ ab. Die endgültige Punktprüfung verwendet weiterhin exakt
den alten Dot-Grenzwert, großenkreisbasierten `distance_to_arc`, vorzeichenbehaftete
Kantendistanz und bei Gleichstand die kleinere RoadId. Kein Flächenraster,
keine Nahtspezialfälle, kein abschneidendes Kandidatenlimit.
Ein fehlerhafter/zu kleiner Chunkbound oder ein Vertex außerhalb des vorbereiteten
Caps fällt für diesen Vertex auf die exakte globale Abfrage zurück.

**Kosten:** S = tatsächliche Anzahl Straßen, V = ausgegebene Vertices, K = konservativ
verbleibende Straßen. Vorher O(S + V·S), danach O(S + V·K) bei eingeschlossenen
Vertices; zusätzliche O(K) temporäre Einträge, jeweils Index + f64. Im ungünstigen
Fall einer weltgroßen Kappe oder vollständiger räumlicher Überlappung bleibt K=S;
keine garantierte konstante oder logarithmische Worst-Case-Abfrage, keine
unbegrenzte Welttabelle. Auf dem bekannten nativen Befund lagen bei 14,0255 m²
212.380 Vertices / 1.154.148 Indizes gesamt vor; das sind **keine** Mengen eines
einzelnen straßennahen Chunks und kein gemessener Gewinn durch diesen Index.

## Anschluss und Nachweis

`layout.rs` bindet das benachbarte Modul `road_proximity_index.rs` ein.
Im Beispiel genau einmal nach dem vorhandenen Chunk-Gate
`road_in_chunk.then(|| world.layout.roads_in_cap(bound.center, bound.cap_radius_rad, 0.45))`
erzeugen. Im Farbloop das Ergebnis von `near.road_near(v.direction)` unverändert
in die alte Farbrampe einsetzen. Keine anderen Weltabfragen umstellen.

Regressionsquelle: `actual_roads_match_full_query_at_junctions_edges_seams_and_poles`.
Sie vergleicht den kompletten Treffer samt Distanz, ID, Breite, Art gegen die
bestehende Punktabfrage mit echten erzeugten Seed-42-Straßen, Bogenmittelpunkten,
Endpunkten, Rand, Cube-Seam, Pol, verschiedenen Margen und ungültigen Bounds;
separater konstruktiver Gleichstand mit umgekehrter ID-Reihenfolge.
Für lokale Kappen gibt es ein K<S-Assert. Ausführen auf dem Prüf-PC im
Produktexample, z. B. `cargo test --locked --example forest_planet_global_play actual_roads_match_full_query`.
Falls die Cargo-Datei den Beispielnamen explizit umbenennt, den registrierten
Forest-Target verwenden. Kein Cargo-/GPU-Lauf auf dem Entwicklungsrechner.

**Offen bei Lasse:** Treffer/Farben tatsächlich vergleichen; in gleicher Szene
S/K, Außenkappen-Fallbacks, Buildzeit und p95/p99 bei Straßen und straßenfernen
Chunks messen, bei Compact und produktivem HD. Keine Aussage über die
verbleibenden Mesh-, GPU-Upload- oder Objektdeformationskosten ohne diese Messung.
