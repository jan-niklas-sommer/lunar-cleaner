# Die beiden Heizroboter des Waldplaneten

Der kleine Roboter trägt eine Druckflasche, eine seitliche Werkzeugtasche und eine blattförmige Klappe. Ein einzelner Brenner erreicht seinen schmalen Arbeitsstreifen. Die große Maschine hat einen eigenen breiten Aufbau mit querliegendem Wärmespeicher, zwei Leitungen, Schulterleuchten und drei separat gelagerten Wärmetauschern. Beide fahren auf geschlossenen Bändern.

[Vorher und nachher, Nahbilder und Arbeitsprobe](../../docs/abnahme/robot-visual-upgrade/README.md) · [Geometrieprüfung](qa/README.md) · [Messwerte und SHA-256](qa/report.json)

## Bearbeiten

[Der Kleine](kleiner_roboter.blend) und [der Große](grosser_roboter.blend) öffnen in Blender 4.5 LTS mit gepackten Texturen. Die Leertaste spielt die 168 Einzelbilder der Arbeitsprobe bei 24 Bildern/s ab. Die Kamera und die drei Flächenleuchten folgen `Studiofahrt`. Für die freie Ansicht die Kamerasicht verlassen. Im Arbeitsbereich **Animation** sind die Achsen eingeblendet. **F12** rendert die aktuelle Pose mit 1.600 × 900 Pixeln. Die Kamera lässt in allen 168 Bildern Platz um die äußersten Teile der Maschinen. Die Textdatei **Lies mich** steckt auch in jeder Blender-Datei.

- Die Sammlungen 10 bis 30 enthalten Fahrwerk, Heizbaugruppen und Aufbau. Einzelteile haben eigene Ursprünge und beschreibende Namen. Gleiche Gussteile können gemeinsame Mesh-Daten nutzen. Für eine Einzeländerung lässt sich die Datenverknüpfung in Blender lösen.
- `NozzleYaw` schwenkt in Blender um das lokale Z, `NozzlePivot` neigt um X. Die mechanischen Anschläge sind als lokale Rotationsgrenzen eingerichtet. In der Zeitleiste liegen Marken für Anfahrt, Heizen, Abbremsen, Abschalten und Halt.
- Die Kurven stammen aus den lokalen Transformationen der Bevy-Aufnahme. Der Bandweg verschiebt die U-Koordinate von Farb- und Normaltextur gemeinsam. Die U-Koordinate läuft in beiden Texturen zyklisch durch. V bleibt zum Bandrand hin begrenzt. Radwinkel und Bandweg sind über ihre Umlaufgrenzen hinweg stetig. Die Laufzeit steuert die Zustandslampen und erzeugt das heiße Luftvolumen an der Mündung.
- Maßgeblich für den wiederholbaren Spiel-Export sind die Python-Profile. Freie Bearbeitungen in einer `.blend` bleiben in dieser Blender-Datei. Wer Änderungen an allen Stufen übernehmen will, überträgt sie in die Profile und erstellt die drei LODs erneut. Der Blender-Generator schreibt ohne `--out` die beiden Quelldateien neu.

## Koordinaten und Vertrag

Ein Meter entspricht einer glTF-Einheit. +X zeigt nach rechts, +Y nach oben, −Z nach vorn. Die Profile verwenden die Breite aus [`assets/balancing.toml`](../../assets/balancing.toml) unter `eisschichten.fahrwerk.roboter.<ID>.modell_breite_m`. Die Winkel und Radien der Maschinen sind Konstruktionsmaße. Tempo, Arbeitsfläche und Bezahlung liegen beim Spiel.

| Knoten | Bezug und Funktion |
| --- | --- |
| `Ground`, `Effect`, `Joint_Signal` | Einziger unverrückter GLB-Ursprung, fester bisheriger Wirkbezug, bisheriger Signalknoten. Ihre Neutralpositionen sind geprüft. |
| `WheelSpin_-1_0` bis `WheelSpin_1_2` | Je drei Rollen pro Seite. Rotation um X aus dem tatsächlich akzeptierten Weg. Die XZ-Positionen entsprechen `aufstand_m`. |
| `BodySpring` | Gefederter Aufbau mit kleinem Hub, Nicken und Rollen. Fahrwerk und Träger bleiben davon unabhängig. |
| `Blink_L`, `Blink_R` | Lokale Y-Skalierung der Augen. Die je drei bisherigen `Status signal_0` bis `Status signal_2` bleiben vorn und hinten erhalten. Blender vergibt beim Import für gleichnamige Objekte zusätzliche Nummern. |
| `NozzleYaw` | Neue Y-Achse durch das Drehgelenk. Anschlag beim Kleinen ±30°, beim Großen ±16°. Gabel und Schlauch schwenken mit. |
| `NozzlePivot` | Bisherige Position im Modell, jetzt Kind von `NozzleYaw` mit lokalem Nullversatz. Kippachse X durch die beiden Lagerzapfen. Bereich −75° bis +9°. |
| `Nozzle` | Bisheriger virtueller Bezug auf der Längsachse, 0,23 Modellbreiten vor dem Zapfen. |
| `HeatOutlet` | Neuer physischer Austritt mittig im gerollten Rand, 0,165 Modellbreiten vor dem Zapfen. Bevy hängt `HeatJet` und darunter `HeatHalo` an. Beide folgen lokal −Z, in Blender +Y. |

Der große Roboter hat von links nach rechts die vier Kopfknoten ohne Suffix, mit `_2` und mit `_3`. Die starre Zuleitung endet am Verteiler. Der Schlauch am Drehkranz geht außen an die stationäre Seite des Kipplagers. Die Kippbewegung dreht die Welle in diesem Lager. Dadurch ist weder ein gedehnter Schlauch noch ein freies Ende nötig.

## Erzeugen und prüfen

Alle Befehle laufen aus der Projektwurzel. Die Profilwerkzeuge verwenden Python ab 3.11, die Standardbibliothek und das vorhandene [Meshkit](../meshkit.py). Das Spiel liest die sechs [binären glTF-Dateien](../../assets/models/bots/arbeitsroboter/). `build.py` schreibt diese Dateien neu.

```sh
python -B art/robot-visual-upgrade/build.py
blender -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/robot-visual-upgrade/qa/test_qa.py
blender -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/robot-visual-upgrade/qa/check.py -- --report target/robot-geometry.json
```

[`drive.py`](drive.py) konstruiert Laufwerk und Wanne, [`heater.py`](heater.py) den Weg vom Träger bis zum Heizeinsatz, [`cabins.py`](cabins.py) die beiden individuellen Aufbauten. [`forge.py`](forge.py) enthält Profile und Werkstoffe. [`export_glb.py`](export_glb.py) teilt identische Geometriepuffer zwischen Baugruppen, bündelt feste Teile je Gelenk und Material und erzeugt die beiden eingebetteten 1024 × 128 px großen Profiltexturen. PBR-Oberflächen behalten UV0, Tangenten und lineare RGBA8-Farben für die Weiterbearbeitung. Die Laufzeit setzt die Gelenke in jeder Stufe direkt. Die GLBs enthalten deshalb keine automatisch abzuspielenden Bewegungsclips.

Zum Erzeugen einer eigenen editierbaren Aufnahme müssen die Ausgabeordner der beiden Aufrufe leer oder neu sein. `--verify-only` prüft vorhandene Blender-Dateien gegen die beiden Aufnahmen, einschließlich der Gelenkgrenzen, der U-Verschiebung und der Texturverbindungen.

```sh
cargo run --locked --example robot_visual_review -- klein arbeit target/robot-k 1920
cargo run --locked --example robot_visual_review -- gross arbeit target/robot-g 1920
blender -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/robot-visual-upgrade/blender_source.py -- --klein target/robot-k/poses.csv --gross target/robot-g/poses.csv --out target/robot-blender
```

Eine neutrale Sichtkontrolle über Cycles ist separat möglich. `--alt` lädt die bisherigen Spielmodelle, `--lod 0` bis `--lod 2` laden die neuen Stufen.

```sh
blender -b --factory-startup --python-exit-code 1 --python art/robot-visual-upgrade/studio.py -- --alt --shots front kopf --out target/roboter/vorher
blender -b --factory-startup --python-exit-code 1 --python art/robot-visual-upgrade/studio.py -- --lod 0 --pitch -71.565 --shots front kopf seite --out target/roboter/nachher
```

## Gestaltung und Herkunft

Die warmen, großen Farbflächen und weichen Kanten orientieren sich an der Bildsprache von [Garden of the Sea](https://store.steampowered.com/app/2887410/Garden_of_the_Sea/). Die mechanische Vorlage für die umschließende Gabel mit seitlichen Lagerpunkten war die [Maßzeichnung des Francis L300](https://francis.co.uk/wp-content/uploads/2018/11/L300.pdf). Geometrie, Farbgebung, Profiltexturen und Bewegungen entstanden für Eisplanet. Aus beiden Referenzen wurden keine Modelldaten, Bilder oder Texturen übernommen. Vorhandene Spielmittel bleiben unter ihren bisherigen Projektbedingungen.
