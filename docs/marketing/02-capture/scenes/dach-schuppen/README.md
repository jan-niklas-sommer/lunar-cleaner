# Schuppentraufe · Vermessung und erster Bildversuch

**dach01 ist eine verworfene Probe.** Der frühe Wärmestrich trifft die Wand hinter dem Zapfen. Die enge Untersicht lässt die freigelegte Dachkante in den Bildern 297 und 312 wie ein Loch wirken. Die Folgefassung [dach-licht](../dach-licht/) setzt erst am Zapfen an.

## Reproduktion

Der [Vermesser](../../director/traufe.rs) verwendet die reguläre Compact-Solo-Sitzung auf `546b4eb0593f4ee735841e65fee639b0b3eb05a2`. Das Originalspiel lädt die Kopie des internen Spielstands `first02` über das Feldbuch. Dort hatte es nach einer Zahlung von 9,00 € das Sturmfeuerzeug ausgewählt. Der Spielstand ruht während der Aufnahmen. Jede Aufnahme beginnt in einer neuen Kopie.

Die Regie verwendet [Spielereingaben](controls.tsv) und [Kamera](rail.tsv). Parameter ab dem privaten Arbeitsverzeichnis des [Starters](../../launch.py) mit dem zum Buildmanifest gehörenden Aufnahmeprogramm und einem neuen Namen pro Durchlauf.

```text
--compact --slot-copy first02 --mode rail --setting TRAUFE 6 --fps 30 --clean
--resolution 540 960 --frames 236 336 3 --max 350 --recipe <Szenenordner>/dach-schuppen
```

Der Scan bei aktivem Bild 6 prüft mit dem vorhandenen Spielpicker die ersten sichtbaren Dreiecke von möglichen Standorten aus. `PLAN` bezeichnet einen Entwurf. Der Wert `first` ist die erste passende Reichweite im Werkzeugkatalog für den jeweiligen Standpunkt. Nur `use_now=true` umfasst das tatsächlich ausgerüstete Gerät. Die Sichtprüfung verleiht weder ein Werkzeug noch einen Wärmepuls. `TRAUFE 9999` lässt bei kürzeren Aufnahmen die Suche aus und behält die Beobachtung bei.

## Messung

Der Seed 42 lädt im regulären Spiel die Frostgeometrie des Schuppens aus `art/claude-cozy/villages/nebengebaeude/schuppen_frost_lod0.glb`. Die Kamera arbeitet in Metern relativ zum ersten kontrollierten Stand. Der Abstand zum Ziel bleibt der echte Abstand vom Spielerauge. In dieser Sitzung ist die Augenhöhe 1,68 m, das Gehtempo 3,5 m/s und die Werkzeuggrenze 1,20 m.

| Signal | Feststellung im externen Protokoll `logs/dach01.log` |
| --- | --- |
| `CAMERA START 53` | Aktives Bild 1 entspricht Dateibild 53. `controls.tsv`, `rail.tsv` und `LIVE` zählen aktive Bilder. `HIT` zählt Dateibilder. |
| `HIT 274` | `Eiszapfen_005`, Instanz `8404v0`, 0,829376 m, Änderung bestätigt |
| `LIVE 223…234` | Alle 93 Eckpunkte ziehen sich bis zum Befestigungspunkt zurück. Der angezeigte Anteil sinkt in elf Stufen von 0,9019608 bis 0. Erst danach wird das leere Mesh ausgeblendet. |
| `HIT 282…289` | Sechs bestätigte Kontakte an `Frost_Dach_00.Snow`, Instanz `8407v0`, 0,924452 bis 1,025669 m |
| `LIVE 251` | 118 von 647 Dacheckpunkten verändert. Größte Verschiebung entlang der lokalen Auflagenachse 0,3472436 Modelleinheiten. |
| `CAMERA RECORD 60` und `336` | Die bezahlte Bodenfläche blieb bei 11,709399427 m². Guthaben 0,009399427 €, kumuliert ausgegeben 11,71 €, unveränderte Quellnummer 1199. |

Die Spielprotokolle verbleiben im privaten Medienbestand. Die SHA-256-Prüfsumme des Protokolls lautet `99e52f0feb5dc8b3d58b8a15e3167d806e805c456fbdfd41438f0e7f862e4850`. Das zugehörige `captures/dach01/take.json` enthält die Prüfsummen von Aufnahmeprogramm, Regie, Original-Assetmanifest und zugrunde liegender Spielstandkopie.

## Auswertung im Code

Im Hauptspiel leitet `global_session_controls.rs` den Solo-Kontakt über `tick_solo_scene_with_sweep` an `global_session_bridge.rs` weiter. `global_object_heat.rs` ermittelt den ersten sichtbaren Treffer mit `resolve_heat_target`. `dispatch_consumed_pulse` prüft die bezahlte Werkzeugreichweite erneut. `global_object_frost.rs` meldet die tatsächlich geänderte Objektmarke. `global_building_frost_deform.rs` und `global_vegetation_icicles.rs` veröffentlichen die Geometrie im originalen Spieltakt. Der Vermesser liest vorhandene Ergebnisse und legt selbst keine Markierung an.

Für einen V12-Host benennt `HOST_SIGHT` ausschließlich die autoritative lokale Sichtprüfung. Ein veränderter Präsentationswert und die sichtbare Bildfolge wären auch dort gesondert nachzuweisen. Die CPU-Referenz `examples/forest_global_building_frost_deform_cpu.rs` und die isolierten Testfeldwerkzeuge sind kein Bestandteil der Aufnahme.
