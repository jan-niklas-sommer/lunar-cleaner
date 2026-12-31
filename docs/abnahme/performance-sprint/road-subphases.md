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

## Exakte WaterKind-Klassifikation nach Terrain-Übergabe

Die unabhängig verifizierte additive Terrain-API `ForestTerrain::water_kind(direction)` ist in `f61701b5a25dad2146e0139a8c783993777e72e0` geliefert. Dieses Paket hat 55647 tatsächliche Legacy-/V1-/V2-WaterKind-Klassifikationen gegenüber der vollständigen Originalabfrage, genaue Grenz-/Ungültigeingaben sowie 13 Terrain-Biome- und 2 Kompatibilitäts-Tests bestanden. Der ursprüngliche vollständige `sample`-Quellkörper bleibt unverändert und die V1-Rezeptidentität nachgewiesen. Die einzige Änderung im produktiven Straßenalgorithmus in diesem Folgecommit: `self.terrain.sample(center)?.water` wird `self.terrain.water_kind(center)?` an **Dreiecksmittelpunkten**. Alle tatsächlichen Vertex-Samples behalten ausdrücklich Original-Position, vollständige Normale und WaterKind. No-op in der Geometrie, keine neue physische oder Frost-Autorität.

Der tatsächliche, isolierte Drei-Wege-Prozess mit genau dem neuen Terrain-Commit misst Original-Road-Algorithmus, reinen Allocation-/Query-Kandidaten (`da734aad`) und denselben Kandidaten mit WaterKind-Mittelpunktabfrage. Gleiches Original-Setup und acht reale Charts, realer Bevy-Mesh-/Image-Datentyp, je drei aufeinanderfolgende Messungen/Medians, `opt-level=2`, keine Cargo-/GPU-/Native-Ausführung. Andere Agenten führten währenddessen einen getrennten Art-Asset-Stage-Lauf inklusive Git-Subprozessen und Dateizugriffen aus; dies ist eine tatsächliche, aber nicht isolierte Hardware-Benchmark-Zahl und keine FPS-Aussage.

| Chart | Original (ms) | Allocation-only (ms) | zusätzlich WaterKind (ms) | Verbesserung vs Allocation-only |
|---|---:|---:|---:|---:|
| Legacy Heimat | 242.240 | 227.004 | 214.817 | 5.4 % |
| Legacy +18m | 237.998 | 224.183 | 197.268 | 12.0 % |
| V2 Heimat | 274.127 | 267.400 | 206.662 | 22.7 % |
| V2 +18m | 258.933 | 257.920 | 205.409 | 20.4 % |

Die ausgewählten V2-Heimat-/18m-Road-Mesh-Mediane sind damit im selben Durchgang 24.6 % / 20.7 % schneller als das ursprüngliche Mesh, ohne eine einzige zusätzliche/fehlende Geometrieprobe oder Qualitätsänderung; die vier leeren Charts liegen bei 0.001–0.006 ms. Tatsächliche nichtleere Rasterzellen-/Vertex-/Dreieckzahlen und alle vier Bevy-Mesh-Fingerprints entsprechen vollständig den zuvor dokumentierten Werten. **8/8 echte Vergleichscharts** bestätigen zwischen allen drei tatsächlichen Algorithmen bitgenaue Body-Space-Positions-, Normalen- und Richtungswerte (`f64::to_bits`), bitgenaue UVs (`f32::to_bits`), gleiche Indizes, Rasterzellen und Wet-Reject-Zähler; sämtliche realen gemalten Bevy-Positions-/Normalen-/UV0-/UV1-/Farb- und Indexarrays sowie ihre FNV-Bitfingerprints stimmen ebenfalls zwischen allen drei Versionen überein. Palette/Habitat unverändert.

Gezielter zusätzlicher produktiver Builder-Regressionsfall: Ein isoliertes Dreieck wird an echter Seed42-Terrain-Niederung mit drei tatsächlich trockenen Eckpunkten und genau bestimmtem Mittelpunkt konstruiert (kein neuer Layout-/Road-Clearance-Nachweis). Der ursprüngliche und beide Kandidaten-Builder verwerfen bei realem Lake-Mittelpunkt und Wetland-Mittelpunkt das Dreieck, während die trockene Kontrollkonfiguration dasselbe Dreieck behält. **9/9 echte Guard-Fälle** im direkten CPU-Prozess bestanden; kein angenäherter Wetland- oder Slope-Grenzwert. Der zurückgehaltene normale Cargo-Unit-Test bleibt zusätzlich Teil der integrierten Prüfung.

Tatsächlicher Beleg `lc-road-subphase-probe-20261231/water_comparison.txt`, SHA256 `df4a09c97f3ef0b5db095c188feb18aa2941a46181048c29e22fd138679b83ce`, Exit 0; Prüfquelle `water_probe.rs` SHA256 `dccfa304dc38278cbc24d2c13ddf06b90d657d99fe2cfa799eef420c88330fff`, exakte drei Road-Quellkopien und tatsächliche Terrain-API-Quellkopie aus Commit f617 daneben. Die zentrale asynchrone Road-Berechnung bleibt zusätzlich nötig, da selbst diese echte Reduktion bei 205–215 ms noch keine flüssige synchrone Main-Thread-Tessellation erlaubt. Integrierte Native-/FPS-/Split-/Koop-Prüfung bleibt offen.

## 01.01.2027 — exakte 14-Schritt-Kontur-Vorauswahl

Quellbasis 062182d9, neuer Algorithmus e8a1cdf7. Der bestehende synchron
exakte Road-Pfad kann weiter eine CPU-Spitze erzeugen. Die eng begrenzte
Änderung lässt das 0,5m Gitter, alle 14 Bisections, die zertifizierte
Innenseite, den ursprünglichen exakten Gewinner/UV/Index und die
Wasserberechnung unverändert. Nur für maximal 64 tatsächliche, endliche
kurze Minor-Arcs, nahezu orthonormale Chart-Achsen und validierten
Radius wird pro Route ein konservativer Sehnen-Cap vorbereitet:
2*sin(length/4) deckt den Arc um seinen Mittelpunkt, Breite/R
überschätzt den entsprechenden Chord, 2e-6 dimensionslose Slack deckt
Rundung. Je kanonischem Rasteredge dieselbe Vorauswahl aller 14
Midpoints: inverse gnomonische Winkelableitung <=1/R, doppelte
maximale Koordinatendistanz zum Edge-Mittelpunkt/R plus Slack
überdeckt die ganze Kante. Das endliche exakte Minimumzeichen <=0
ist identisch zu ANY unveränderter exakter Stationsabfragen <=0;
damit entfällt die wiederholte Vollabfrage der nur zum Vorzeichen
nötigen Distanzen. Endgültige Corner-/UV-Gewinner bleiben unverändert
nach total_cmp sortiert. Unzulässiger Bereich, zu viele Routen,
nicht-unit/degenerate/zu lange Arc-Eingaben oder ungültiger Chart
behalten vollständig die historische Abfrage. Keine Änderung der
gespeicherten Straße, Terrainhöhe, Kollision oder Frostautorität.

### Tatsächliche isolierte Messung

Aktuelle Original-Produktionsquellen und unveränderte vorherige
Road-Tessellation bei Seed42/Compact Medium R=2000, tatsächlicher
Legacy- und ausgewählter V2-Weltprofil, echter DecorStream mit
Original-Resident-IDs. Cached rustc opt-level=2, originale Bevy Mesh-
Typen. Eine separat aktivierbare reine edge_station-Aufrufzählung
in den temporären Quellen, deaktiviert während der Zeitmessungen.
Exakte produktive Ausdrücke unverändert, drei Alt-/Neu-Paarmessungen
je Chart, Median; keine Cargo-/GPU-/native Spielausführung.

| Chart | Alt edge_station | Neu edge_station | Alt ms | Neu ms | Raster / Vertices / Dreiecke |
|---|---:|---:|---:|---:|---|
| Legacy Heimat | 1.503.125 | 525.568 | 185.904 | 97.547 | 24414 / 16018 / 26054 |
| Legacy +18m | 1.503.723 | 525.933 | 211.671 | 127.608 | 24429 / 16025 / 26069 |
| V2 Heimat | 1.412.775 | 483.267 | 215.759 | 123.654 | 22945 / 15430 / 25240 |
| V2 +18m | 1.413.321 | 484.246 | 208.242 | 132.133 | 23013 / 15445 / 25275 |

**8/8 echte Charts bitgenau gleich** (vier weitere Pol-/Nahtcharts ohne
Straßen, null Aufrufe): alle f64 Körperpositionen, Normalen und Directions
über to_bits, alle f32 UVs über to_bits, exakt gleiche Reihenfolge/
Indizes/Rasterzellen/Vertex- und Dreieckzahlen, Wet-Reject-Zähler
(hier jeweils null), tatsächliche Bevy-Mesh-Positions-/Normalen-/
UV-/Indexarrays ebenfalls gleich. Unveränderte Materialien/Painter und
physischer Straßenvertrag. Tatsächliche edge_station-Aufrufe ca. 65–66%
weniger; isolierte Mesh-Mediane ca. 37–48% kürzer. Keine Behauptung,
dass die synchrone Restzeit für 60 FPS reicht oder das native Flackern
behoben ist. Der neue produktive Unit-Test vergleicht zusätzlich
vollständige Alt-Sign-Abfragen an echten Rasteredge-Proben und
außergewöhnliche Fallbacks; zentraler Cargo-Test bleibt offen.

Beleg: private tools/world_design/large/.historical-fixture/
road_contour_compare.rs.txt SHA256 f77f81a4f0655ed1b4bfc6d5c19ba77c1ba197633e4981f640e3dbba0c90bd1d; Prüferquelle
road_contour_compare.rs SHA256 1446a110a11b9372953cdac23a65b307cbe64074a90e4ef4216d9be782279a13. Temporäre Quellen/EXE nicht
eingecheckt. Tatsächlicher integrierter Native-Frame-/Slow-Walk-
und Sichtnachweis bleibt offen, keine neue Performancefreigabe.

## 01.01.2027 — konservative Stations-/Gewinner-Vorauswahl

Ausgang aa83dc61 (bestehende bitgenaue Cap/14-Schritt-Kontur). Der
native Trace hatte noch 40.699/42.056ms `game_road_mesh_cpu`; diese
Restspitzen sind keine Render-GPU-Zeit. Dieser Patch ändert nur den
inneren Builder: vorhandene validierte Minor-Arc-Caps erhalten exakt
berechnete Endpunkte/Endtangenten und Sinus/Chord der Breite. Für eine
eindeutige Station vor/an/hinter dem Arc (positive Startprojektion,
Tangentenvorzeichen mit Reserve) lässt sich das Vorzeichen über die
monotone orthogonale Distanz bzw. den Endpoint-Chord bestimmen. Nur
bei eindeutiger Grenze außerhalb der konservativen 2e-8 Reserve wird
kein teures `atan2`/sin/cos ausgeführt. Stations-/Breitengrenzen,
Ausnahmeprofile, ungültige Projektionen und unklare Punkte behalten
die alte exakte Abfrage. Die Cap-Bedingungen prüfen zusätzlich die
Axis-Einheit/Orthogonalität. Alle 14 Bisections bleiben unverändert.

Auch der genaue Gewinner darf bekannte Verlierer auslassen: aus dem
bisherigen konservativen Cap folgt via Dreiecksungleichung und
Chord <= Winkel eine untere Grenze `(dist(center,q)-reach)*R` für
jeden möglichen exakten Kantenabstand. Nur strikt größere endliche
Grenzen als der schon exakt bestimmte Gewinner werden ausgeschlossen;
Gleichstände, Verbesserungen und nicht zertifizierte Fälle behalten
exakte Stationsabfrage und `total_cmp`-Reihenfolge. Die exakten UVs,
Vertex-Reihenfolge, ursprünglichen Terrain-Samples/Wasserprüfungen,
Indizes, Materialien und Kollisions-/ACK-/Owner-Verträge ändern sich
nicht. Keine flächen-/detailreduzierte Variante.

Tatsächliche isolierte paired CPU-Prüfung mit Opt2 + vorhandenen
Bevy-0.20.1-Mesh-Typen: Alt ist exakt aa83dc61 Road-Quellstand,
beide Seiten verwenden dasselbe tatsächliche Legacy/ausgewählte V2
Seed42 Terrain/Layout/DecorStream der vorhandenen eingefrorenen
Prüfvorrichtung. Instrumentierte einzelne `edge_station`-Aufrufzählung
(nur fürs Zählen aktiviert), je drei Alt-/Neu-Mesh-Messungen pro Chart,
Median. Kein Cargo-/GPU-/Spielstart.

| Chart | Alt edge_station | Neu edge_station | Alt ms | Neu ms | Raster / Vertices / Dreiecke |
|---|---:|---:|---:|---:|---|
| Legacy Heimat | 525568 | 193910 | 93.110 | 74.123 | 24414 / 16018 / 26054 |
| Legacy +18m | 525933 | 194299 | 94.725 | 73.994 | 24429 / 16025 / 26069 |
| V2 Heimat | 483267 | 183989 | 126.232 | 102.732 | 22945 / 15430 / 25240 |
| V2 +18m | 484246 | 184541 | 125.720 | 106.293 | 23013 / 15445 / 25275 |

**8/8 tatsächliche Charts bitgleich**, inklusive vier leeren Pol-/Naht-
Charts: exakte `to_bits`-Körperpositionen, Normalen, Directions, UV,
Reihenfolge, Indizes/Raster/Vertexzahlen, Wet-Reject-Zähler und gleiche
fertige Bevy Mesh-Attribute/Indexarrays. In den vier vollen Charts
ca. 62–63% weniger Stationsabfragen, ca. 15–22% kürzere isolierte
Mesh-Medianzeit. Zusätzlich direkt aus aktuellem Produktions-Unit-Test
entnommene echte Streckenkanten-/Breitengrenzfälle auf fünf Radien
(1,1000,2000,6000,1000000m) erfolgreich; beide exakter Fallback und
zertifizierte Abkürzung tatsächlich erreicht. Der integrierte Unit-Test
vergleicht zudem exakten Edge/U/V-Gewinner auf allen echten Rasterkanten.

Private temporäre Prüfvorrichtung: `lc-road-sign-fast-20270101/compare.rs`,
`comparison2.txt`; keine temporären Exe/Quellen im Repo. Beleg betrifft
CPU-Teilzeit, nicht garantierte native Frame-/GPU-/End-to-End-Verbesserung.
Die tatsächliche neue Chrome-/native A/B-Messung und zentrale Cargo-
Prüfung bleiben beim Kernteam offen.