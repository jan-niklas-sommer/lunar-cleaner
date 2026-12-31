# E244: Road-/Habitat-Subphasen, Performance-Sprint

**Status:** tatsächlicher isolierter CPU-Nachweis; kein neuer integrierter nativer FPS-, Ladebildschirm-, Bild- oder Koop-Nachweis. E250 bleibt offen. Grundlage ist `32ec1b30cd53894cfdd4daeceddb672016d49755`; die gemessene zentrale Chrome-Spitze `game_road_patch` von ca. 194–198 ms ist der Anlass, nicht die hier reproduzierte einzelne Laufzeit.

## Tatsächliche Messung

Direkter gecachter `rustc --edition 2024 -C opt-level=2 -C debuginfo=0` CPU-Prozess, keine Cargo-/GPU-Ausführung und kein Bevy-Scene-/ECS-Start. Originale Produktionsfunktionen `preview_global_roads::road_mesh`, `global_materials::{stamp,paint_road,biome_palette_image}` und `LocalFrame` mit unveränderten Ausdrücken/echten `bevy_mesh::Mesh`/`bevy_image::Image`-Typen (kein Mock). Für die zwei privaten Materialfunktionen und LocalFrame wurden nur deren Originalfunktionsblöcke ohne die nicht erforderlichen ECS-/Renderer-Abhängigkeiten in den fokussierten Prüfprozess übernommen. Die tatsächliche veröffentlichte Decor-Auswahl und Chartprojektion stammen aus der eigenständig zuvor bitgleich geprüften E244-Cached-Anchor-Projektion (`2eed3b7f`). Seed 42, Compact 2-km-Radius, `DecorSettings::globe_preview()`, originale Legacy-Terrain-Variante und ausgewähltes V2-Terrain mit derselben Default-Layout-Konfiguration; echte Resident-Road-/Village-/Nature-ID-Auswahl. Heimatort, 18 m nach Osten, Polchart und normierte Diagonalrichtung, keine erfundenen Teststraßen. Je drei aufeinanderfolgende Messungen, Median; die Zeit variiert mit anderen laufenden CPU-Arbeiten.

| Welt / Chart | Straßen / Pflanzen | Zellen / Vertices / Dreiecke | Road-Mesh alt isoliert (ms) | Paint (ms) | Habitat (ms) |
|---|---:|---:|---:|---:|---:|
| Legacy Heimat | 13 / 500 | 24414 / 16018 / 26054 | 245.305 | 0.379 | 8.258 |
| Legacy +18m | 13 / 500 | 24429 / 16025 / 26069 | 239.185 | 0.343 | 7.446 |
| V2 Heimat | 13 / 500 | 22945 / 15430 / 25240 | 273.651 | 0.293 | 5.884 |
| V2 +18m | 13 / 500 | 23013 / 15445 / 25275 | 279.316 | 0.326 | 4.455 |

Die vier weiteren Charts ohne Straße: Road-Mesh 0.003–0.004 ms, Paint 0, Habitat 0.674–5.574 ms. Die tatsächliche V2-Biome-Cube-Palette 2-km (64×64×6 RGBA8) kostet 65.471 ms (zweiter Lauf 51.694 ms), die unveränderte Legacy-Neutralpalette ca. 0 ms. Der aktuelle `BiomePaletteKey` baut die Cube-Palette **nur beim Wechsel des unveränderlichen Rezeptprofils** neu, nicht bei der gewöhnlichen 18-m-Chart-Aktualisierung. Das lokale Habitat stempelt die tatsächlichen 1024² RGBA-Bytes neu. Paint arbeitet mit tatsächlichen Bevy-Mesh-Attributen. **Die wiederkehrende Road-Spitze ist eindeutig tatsächliche E244-Road-Tessellation**, nicht Habitat, Paint oder reine Chartprojektion.

## Eng begrenzte exakte Änderung

- Unveränderte sphärische Distanz, Station, Reihenfolge und `total_cmp`-Tie-Bindung; laterale U-/V-Berechnung nur für die gewinnende Route statt jeder Route, beim reinen Contour-Zeichenvergleich kein UV nötig.
- Schon exakt klassifizierte Grid-Corner/Contour-Endpunkte verwenden dieselbe gespeicherte RoadPoint-Messung, anstatt die gleiche nächste Route erneut zu berechnen. Neue Bisections behalten 14 Schritte, mathematisch identische Reihenfolge und ausgewählte innere Seite. Keine Reduktion der Gitterauflösung oder Vertex-/Index-Menge.
- Das Clipping eines Dreiecks mit drei binären Corner-Klassifizierungen ergibt höchstens vier Polygon-Vertices. Feste lokale Arrays statt zweier kleiner Heap-Vecs je bedecktem Dreieck. Keine Umordnung der Indizes, keine veränderte Wetland- oder Erdprüfung.
- Zusätzlicher Quellen-Regressionsfall vergleicht die ursprüngliche vollständige Gewinnerdistanz-/UV-Formel exakt (`to_bits`) mit der neuen Gewinner- und Sign-Funktion für 625 Punkte. Die isolierte CPU-Hauptprüfung unten führt den vollständigen Alt-/Neu-Algorithmus direkt aus; der neue Quellen-Unit-Test wartet auf die gemeinsame Cargo-Test-Abnahme.

Gepaart im selben CPU-Prozess, je drei Alt-/Neu-Messungen pro Chart bei identischem Input:

| Chart | Road alt (ms) | Road neu (ms) | Paint neu (ms) | Habitat (ms) | Tatsächlicher Mesh-Bitfingerprint (inkl. Farbe/UV/Indices) |
|---|---:|---:|---:|---:|---|
| Legacy Heimat | 259.856 | 236.874 | 0.309 | 8.178 | `70feb38f6c174735` |
| Legacy +18m | 252.960 | 238.804 | 0.263 | 7.743 | `ef3147042f700bb2` |
| V2 Heimat | 203.980 | 206.926 | 0.231 | 3.687 | `2add33a4fd6c9e8d` |
| V2 +18m | 216.430 | 224.090 | 0.396 | 4.089 | `f6b1309d93a27a20` |

**Keine nachweisbare V2-Beschleunigung durch diese kleinen Änderungen**; der Legacy-Lauf war in diesem Durchgang etwa 6–9 % schneller, die beiden V2-Mediane dagegen geringfügig langsamer. Der eliminierte Allokations-/Wiederholungsaufwand ist tatsächlich vorhanden, aber die Hauptlast bleibt. Keine FPS-Versprechen. Alle acht Charts (inkl. vier ohne Straße) bestätigen im selben Prozess vollständig gleiche alte/neue Body-Space-Positions-, Normalen-, Richtungs-, UV- und Indexarrays, Rasterzellzahl und abgelehnte Lakedreiecke (in den vier Heimatpatches alle 0). Das tatsächlich erzeugte Bevy-Road-Mesh nach Material-Paint hat vollständig gleiche Positions-/Normalen-/UV0-/UV1-/Farb-Attribute und Indizes; alle vier nichtleeren Bitfingerprints stimmen zusätzlich mit der unabhängigen ersten Originalmessung überein. Alle Habitatmatrizen und 4-MiB-Pixelpuffer blieben unverändert (FNV `bd2659e90277fbd6`, `67aea78f7c9aa55c`, `28ada5e4cd414d5e`, `d8e179876667eb3c` Heimat- und 18-m-Chart); ausgewählte Palette unverändert `d2c94dc84a73cda9`, Legacy `81d23fd7003c2305`.

## Nächster echte Performance-Hebel (getrennt reservierte Pakete)

- `road_mesh(&ForestTerrain,&ForestLayout,&LocalLayout,LocalFrame)->Option<Mesh>` ist bereits eine reine CPU-Schnittstelle ohne ECS-/AssetServer-/Render- oder Mutationszugriff. Bestehende bestätigte Decor-Presentation-Key-/Profil- und immutable Layout/Terrain/Frame-Witness an den begrenzten Worker übergeben; den alten visuellen Road-Patch weiterhalten und neuen `Mesh` auf Main ausschließlich nach vollständiger Prüfung des aktuellen Schlüssels/Observers/Fensters publizieren. Die gegenwärtige `Painter::habitat`, `Painter::road`, tatsächliche Mesh-Publikation und danach ursprüngliche gemeinsame Acknowledgement-Reihenfolge bleiben auf dem Main-Thread; keine zweite Straßen-, Frost- oder Koop-Autorität. `None` darf nur bei leerer echter Road-Auswahl erfolgreich sein. Split/Koop mit identischem tatsächlichen Paar-/Revision-Witness, stale oder fremde Ergebnisse ablehnen. Separates Worker-Paket führt diese zentrale Integration aus.
- Bei jedem tatsächlichen Road-Dreieck wird bisher `terrain.sample(center)?.water` benutzt. `sample` berechnet zusätzlich vier zentrale Höhen-Normalenproben, obwohl deren Ergebnis hier nicht benötigt wird. Etwa 25k Dreiecke × vier teure zusätzliche Höhenqueries pro Patch. Neue exakt selbe WaterKind-Query, mit unverändertem Legacy-/V2-Elevation-/Moisture-Rezept und V1-Historienquellnachweis, ist separat dem Terrain-Eigentümer zugewiesen. Keine Abkürzung über geschätzte Höhe, keine gelockerten Wetland-Grenzen, keine Terrain-Änderung in dieser Revision. Erst nach echter Terrain-Quellenübergabe und nachgewiesener WaterKind-Gleichheit wird diese rein zweckgebundene Schnittstelle für Dreiecksmittelpunkte eingesetzt; Vertices behalten die echte vollständige Normale und Bodenlage.
- Das einmalige 52–65-ms-V2-Biome-Image kann später als reine immutable Rezept-CPU-Arbeit vorab vorbereitet werden; Upload/Materialpublikation mit exakt aktuellem `BiomePaletteKey`. Gewöhnliches Habitat/Paint ist im vergleichsweise kleinen Millisekundenbereich; nicht zuerst diese Qualität reduzieren. `global_materials.rs` bleibt unverändert.

Lokale Belege `lc-road-subphase-probe-20261231/baseline.txt` SHA256 `0a045ed764c1bb98ed35eda2b76621ed381ce61a787a5ece8d1e2a95dfdaee9d` und `comparison.txt` SHA256 `fee51c2e5bdac4c813ba6671fbf93adc88964c8fce9f9157bb16afbce6a6090c`; reproduzierbare Prüfquelle `probe.rs` SHA256 `28b228f2e0faa6d2aae7f156a19f75c6ac0133171aad917ea4352b1b9b42b38f`, exakte Alt-/Neu-Quellkopien daneben. Beide direkten Läufe Exit 0. Die zentrale native Frame-/Input-/Loading-Trace, GPU- und visuelle Prüfung, tatsächliche Straßen-/Koop-Aktualisierung im integrierten Spiel bleiben offen.
