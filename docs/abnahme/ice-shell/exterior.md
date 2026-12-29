# Außenflächen der Eisschicht an Gebäuden

Prüfprotokoll vom 29.12.2026 für `feature/frozen-world-ice-shell`. Die Prüfung verwendet alle 24 Original-GLBs. Sie wurde als geometrische Vergleichsrechnung mit Python im Arbeitsspeicher durchgeführt. Die Abdeckung bezieht sich auf Stichproben der statischen Geometrie im Modellraum. Beleuchtung, Transparenz, Dithering, Framerate und die Sichtbarkeit unter Schnee werden separat im Spiel geprüft.

## Datenstand und Nachprüfung

- Basis des Auftrags ist `054a04f8c56d0b20c93645d45f7ea7d29c81b1ef`. Der Arbeitsstand vor den lokalen Änderungen war `74fc27865774002fb10593f5a6ce1eb33fee1d69`.
- Die Originaldaten liegen in [art/claude-cozy/villages](../../../art/claude-cozy/villages) mit Git-Baum `2df73a498e72e1575d082fce1e48bd31d491fa60`. Je Tabellenzeile ist der Pfad `art/claude-cozy/villages/<Modell>_lod<LOD>.glb`. Die Grundrisse und Türgelenke kommen aus `daten/<Dateistamm>.json` im selben Verzeichnis.
- [CABIN_DATA](../../../src/forest_planet/preview_building_data.rs) hat den Git-Blob `ce08f5a16b8edf028277dcc45d4dcdce70c21e64`. Die Türblatttiefen stammen aus den Minima und Maxima der lokalen Z-Koordinaten aller Türprimitiven über die drei LODs, wie im [Generator](../../../tools/forest_preview_building_data.py).
- Der geprüfte Produktionscode liegt in `d4476416`. [exterior.rs](../../../src/forest_planet/ice_shell/exterior.rs) hat den Blob `176693468d27de8825192693e092961d619e136c`, der Aufbau in [geometry.rs](../../../src/forest_planet/ice_shell/geometry.rs) den Blob `169ac71c19140fb230558b52eb562a5340a73aa5`. Gegenüber der separaten Rasterrechnung sind Tests hinzugekommen. Die Prüfrechnung übernimmt die GLB-Positionen und Grundrisse als f32, interpoliert die Schnittpunkte in f32 und rechnet die Projektion und Normalen mit Python-Floats. Grenzfälle können gegenüber Rust abweichen.

Die sieben kleinen Rust-Regressionstests decken unter anderem die beiden durchgehenden Hölzer aus der Bildprüfung, die Schnittkanten, den Weber-Anbau, das Obergeschoss und offene Tore ab. Der folgende Aufruf prüft diese Fälle im Produktionscode. Die nachfolgenden Raster- und Bewegungszahlen stammen aus der gesonderten Vergleichsrechnung.

```powershell
cargo test --example forest_global_building_frost_deform_cpu ice_shell::geometry::exterior::tests
```

## Was auf den Aufnahmen der Försterhütte zu sehen war

Die Ausgangsaufnahmen der frühen Fassung `cold2` mit den Kameras `cabin` und `distance` der [Fotoroute](../../../src/forest_planet/ice_shell/review.rs) zeigten links im Giebel ein großes braunes Dreieck und hinten an der Seitenwand mehrere braune Stammabschnitte. Das Dreieck gehört zur schrägen Unterseite des Dachüberstands. Die einzelnen Bretter reichen vorn bis Z = −4,708 und hinten bis Z = 3,178. Die Rückseiten der Stämme an der hinteren Ecke reichen über die gesamte Raumbreite. Beide Flächenarten kreuzen die Raumgrenze.

Die Auswahl schneidet die außen liegenden Stücke an den Wandachsen ab. Bereits außen liegende Nachbarflächen bekommen dieselben Schnittpunkte. Dadurch kann die Schale die Kanten der Rundhölzer gemeinsam nutzen. Das Original behält seine Materialzuordnung, seine Eckpunkte, seine Kollision und sämtliche Öffnungen.

Die Rückprojektion nutzt Seed 42, Dorf 353, Slot 1, 1920 × 1080 und den auf drei Nachkommastellen erfassten Ursprung `(-13.396, -0.238, 7.356)` mit Front `(0.872, 0, 0.490)`. Die Modellachsen sind Y nach oben, Z entgegen der normierten Front und X = Y × Z. Aus den Kameradaten von `cabin` bzw. `distance` wird pro Pixel ab links oben ein Strahl in Modellkoordinaten gebildet. Bei normierter Blickrichtung F, rechter Kameraachse R und oberer Kameraachse U ist seine Richtung proportional zu `F + ((x−960)R + (540−y)U) · tan(FOV/2) / 540`. Der nächste von vorn getroffene Ausschnitt der Root-Geometrie wird vor dem Materialversatz geprüft.

| Aufnahme | Dachüberstand (x,y) | Hintere Rundhölzer (x,y) | Bewusst frei (x,y) |
| --- | --- | --- | --- |
| cabin | (480,338), (540,281), (590,185), (491,432) | (1302,607), (1308,650), (1305,673) | Türlaibung (850,627) |
| distance | (558,389), (582,353), (624,284), (600,425) | (1255,601), (1260,627), (1260,645) | Innenraum (829,574) |

Alle 14 zuvor fehlenden Strukturpunkte liegen nach dem Zuschnitt auf ausgewählten Teilflächen. Die beiden Kontrollpunkte bleiben frei. Die Pixel sind Diagnosepunkte auf den genannten Ausgangsaufnahmen. Der Strahltest belegt die Zuordnung zur Geometrie. Eine Bildabnahme nach dem Umbau erfordert die erneute native Aufnahme.

## Methode für alle Gebäude

1. Im Basis-GLB alle indizierten Dreiecke des statischen Knotens und Meshs `Root` mit ursprünglicher Reihenfolge der Eckpunkte und Materialnamen einlesen. Fenster, Feuer, Türbeschläge und Innenausstattung bleiben mögliche Sichttreffer im Nenner. Die bewegten Geschwister und das gesonderte Frost-GLB sind aus der Sichtprojektion ausgenommen.
2. `Exterior::for_model`, `accepts_material` und `emit` geometrisch nachbilden. Die kurze Achse jeder Wandbox liefert ihre Mittelebene. Beim Weberhaus gilt zusätzlich der Grundriss des Flügels. Am Ausguck bestimmt das Balkonende die obere Fassadenachse. Der Raum unter jedem Sturz bleibt frei. Bei außen angeschlagenen Toren schließt der Schutzbereich die Türblatttiefe an den Pfosten ein. Für durchgehendes Holz die Schnitte entlang der langen Achse auswerten. Nur der jeweils ausgewählte Teil des Dreiecks zählt als Treffer.
3. Orthografisch aus +X, −X, +Z, −Z und +Y auf die Originaldreiecke projizieren. Die Bildachsen sind für X die Achsen Z/Y, für Z die Achsen X/Y und für Y die Achsen X/Z. Der Rasterpunkt ist `((i + 0.423) / 8, (j + 0.267) / 8)` Meter für ganzzahlige i und j. Sichtbar ist der nächste zur Kamera gewandte Treffer mit Modell-Y ≥ 0. Die Tiefe wird baryzentrisch interpoliert. Die Zählung umfasst je Richtung alle Rasterpunkte mit Treffer. Mehrere Ansichten desselben Bauteils können getrennt zählen.
4. Für die Innenprobe pro Raum parallel zu ±X und ±Z von seiner jeweiligen Mittelebene zur Wand blicken. Das Querraster bleibt innerhalb der Wandachsen und zwischen Bodenoberkante und niedrigster Wandoberkante. Am Obergeschoss gelten dessen eigene Höhen. Nur der nächste zugewandte Treffer vor der Wandachse zählt. Der Blick durch eine Tür auf einen Außenpfosten zählt dadurch nicht als Innenwand. Geprüft werden acht Haupträume, der Weber-Flügel und das Obergeschoss des Ausgucks.
5. Die geschnittenen Teilflächen wie in `Builder` an gleichen Positionen zusammenführen. Der Schlüssel ist jede Komponente in Metern mal 100 000, zur nächsten Ganzzahl gerundet. Kanten nach ungeordnetem Indexpaar zählen. Jeder einfache Rand bekommt zwei Dreiecke zum Original und jeder seiner Punkte eine Kopie ohne Versatz. Vor dem Anfügen der Ränder hatte jede Kante in allen 24 Modellen höchstens zwei Nachbarflächen. Jeder Randpunkt hatte genau zwei Randnachbarn. Keine zwei am selben Punkt beginnenden Randkanten liefen in dieselbe Richtung, geprüft mit dem Skalarprodukt der Einheitsrichtungen größer als `1 − 10⁻¹⁰`.
6. Für die Türprobe die nach Innenwinkel gewichteten Normalen, die Dickenfunktion, die Faltenbegrenzung und die Randstreifen aus `geometry.rs` nachbilden. Die Grunddicke war [haus_m](../../../assets/balancing.toml) = 0,038 m. Geprüft wurden halber und voller geometrischer Versatz. Pro Tür 31 gleichmäßig verteilte Winkel einschließlich geschlossen und offen aus den Quelldaten verwenden. Die Dreiecke in das lokale System des jeweiligen Türblatts zurückdrehen und gegen die sechs Ebenen der lokalen Positionsgrenzen jedes bewegten GLB-Primitivs schneiden. Bei neun Türblättern über drei LODs und zwei Versatzstufen ergeben sich 1.674 Prüfstellungen. Es gab keinen Schnitt mit dem Inneren einer dieser Boxen. Zwischenwinkel, weitere Dicken und beliebig verteilte lokale Schmelzstellen sind durch diese Stichprobe nicht vollständig abgedeckt.

## Ergebnisse

**Quelle** zählt jedes ganz oder teilweise verwendete Originaldreieck einmal und stellt es der Gesamtzahl statischer Dreiecke gegenüber. **Zuschnitt** zählt die daraus entstandenen Dreiecke vor dem Rand. **Schale** und **Punkte** umfassen die Randstreifen, jeweils für den kalten Stand vor lokaler Unterteilung. **Außen** und **innen** zählen ausgewählte Ersttreffer gegenüber allen Ersttreffern des jeweiligen Rasters. Die Prozentwerte sind Ansichtsanteile und dienen ausschließlich der technischen Bildprüfung. Sie verändern weder Auftaufläche noch Belohnung oder Frostmarken.

| Modell | LOD | Quelle | Zuschnitt | Schale | Punkte | Außen | Innen |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Alle acht** | 0 | 225.895 / 449.144 | 239.450 | 326.586 | 191.172 | 106.247 / 115.056 | 0 / 32.481 |
| **Alle acht** | 1 | 136.384 / 265.126 | 148.183 | 197.417 | 115.851 | 107.467 / 114.780 | 0 / 32.522 |
| **Alle acht** | 2 | 68.173 / 117.874 | 77.959 | 112.265 | 68.406 | 107.582 / 115.212 | 0 / 32.597 |

Über alle acht Modelle liegen die äußeren Trefferanteile bei 92,34 % in LOD0, 93,63 % in LOD1 und 93,38 % in LOD2. Im Innenraster blieben alle 97.600 Treffer frei. Die Summe mehrerer Modelle beschreibt den Geometrieumfang der Stichprobe. Reale Zeichenvorgänge, Überzeichnung, Materialteilung, Speicher und GPU-Zeit hängen von der jeweiligen nativen Szene ab.

### Einzelwerte nach Modell und LOD

| Modell | LOD | Quelle | Zuschnitt | Schale | Punkte | Außen | Innen |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `haeuser/huette_foerster` | 0 | 31.806 / 60.660 | 33.838 | 45.574 | 26.560 | 12.542 / 13.434 | 0 / 3.298 |
| `haeuser/huette_foerster` | 1 | 19.171 / 35.404 | 20.987 | 27.341 | 15.931 | 12.595 / 13.397 | 0 / 3.300 |
| `haeuser/huette_foerster` | 2 | 10.210 / 16.224 | 11.802 | 16.502 | 9.941 | 13.044 / 13.540 | 0 / 3.300 |
| `haeuser/huette_kraeuter` | 0 | 26.070 / 51.224 | 27.896 | 36.920 | 21.418 | 11.644 / 12.420 | 0 / 3.119 |
| `haeuser/huette_kraeuter` | 1 | 18.930 / 35.566 | 20.538 | 27.194 | 15.835 | 11.631 / 12.374 | 0 / 3.119 |
| `haeuser/huette_kraeuter` | 2 | 9.299 / 15.208 | 10.675 | 15.081 | 9.112 | 11.649 / 12.333 | 0 / 3.119 |
| `haeuser/huette_fischer` | 0 | 30.976 / 58.984 | 33.373 | 44.835 | 26.040 | 12.787 / 13.698 | 0 / 3.300 |
| `haeuser/huette_fischer` | 1 | 18.175 / 34.198 | 20.218 | 26.526 | 15.421 | 12.938 / 13.667 | 0 / 3.300 |
| `haeuser/huette_fischer` | 2 | 9.838 / 16.244 | 11.519 | 16.093 | 9.700 | 12.957 / 13.663 | 0 / 3.300 |
| `haeuser/huette_weber` | 0 | 30.133 / 68.286 | 31.732 | 46.004 | 27.421 | 14.225 / 15.484 | 0 / 4.903 |
| `haeuser/huette_weber` | 1 | 18.407 / 41.714 | 19.878 | 28.630 | 17.201 | 14.509 / 15.368 | 0 / 4.903 |
| `haeuser/huette_weber` | 2 | 11.645 / 21.952 | 12.957 | 19.583 | 12.079 | 14.527 / 15.515 | 0 / 4.903 |
| `haeuser/huette_ausguck` | 0 | 38.560 / 69.082 | 40.646 | 55.306 | 32.291 | 15.721 / 16.882 | 0 / 6.014 |
| `haeuser/huette_ausguck` | 1 | 22.572 / 40.774 | 24.388 | 33.112 | 19.500 | 15.884 / 16.854 | 0 / 6.016 |
| `haeuser/huette_ausguck` | 2 | 11.775 / 19.372 | 13.295 | 19.497 | 11.933 | 15.732 / 16.839 | 0 / 6.016 |
| `haeuser/huette_baecker` | 0 | 34.934 / 73.042 | 37.144 | 50.660 | 29.562 | 14.109 / 15.375 | 0 / 3.798 |
| `haeuser/huette_baecker` | 1 | 20.598 / 42.264 | 22.550 | 30.038 | 17.547 | 14.358 / 15.373 | 0 / 3.798 |
| `haeuser/huette_baecker` | 2 | 10.639 / 18.866 | 12.323 | 17.697 | 10.766 | 14.496 / 15.389 | 0 / 3.798 |
| `nebengebaeude/scheune` | 0 | 14.180 / 41.118 | 14.929 | 24.171 | 14.798 | 20.547 / 22.629 | 0 / 6.477 |
| `nebengebaeude/scheune` | 1 | 4.315 / 17.356 | 4.928 | 8.396 | 5.297 | 20.904 / 22.619 | 0 / 6.524 |
| `nebengebaeude/scheune` | 2 | 1.243 / 5.312 | 1.528 | 3.148 | 2.135 | 20.599 / 22.829 | 0 / 6.571 |
| `nebengebaeude/schuppen` | 0 | 19.236 / 26.748 | 19.892 | 23.116 | 13.082 | 4.672 / 5.134 | 0 / 1.572 |
| `nebengebaeude/schuppen` | 1 | 14.216 / 17.850 | 14.696 | 16.180 | 9.119 | 4.648 / 5.128 | 0 / 1.562 |
| `nebengebaeude/schuppen` | 2 | 3.524 / 4.696 | 3.860 | 4.664 | 2.740 | 4.578 / 5.104 | 0 / 1.590 |
