# Waldplanet · Werkzeugprobe für die Beta am 28.12.2026

## Stand

Im lokalen [E247-Spiel](../../../examples/forest_planet_play.rs) ersetzt `d2ddbbac` die früheren flachen Werkzeugbilder. Die getrennte Startkopie mit dem Werkzeugstand `56391ab6` hat den SHA-256-Wert `ff35a3a3ca2ea8acf5102384ff947a2b48593db424be317e3d01bf63d9b071ab` für die EXE. Das Kernteam hat `1292de35` für das gemeinsame Paket übernommen. Laut [Übergabe des Kernteams](../../koordination/kernteam.json) liefen Normalstart, Kauf, Speichern und Neustart erfolgreich. Die getrennten Desktop-Starter für Normal und Sandbox verwenden `1292de35` mit High. Die zusätzliche Prüffassung `ad5c0e48` reserviert die Mesh-Handles beim Start und überträgt die Daten erst bei der ersten Nutzung. Sie erweitert die automatisierte Hüttenprobe um den Zulauf bis zur Gehgrenze. Die Formgebung ist identisch.

## Was jetzt im Spiel passiert

- [Atem und Feuerstein](../../../src/forest_planet/tool_vfx/mist.rs) verwenden bewegte räumliche Teilwolken beziehungsweise einen kurzen Fächer glühender Splitter am Schlagpunkt. Am Stein gibt es keine Flamme. Nach 0,25 Sekunden ist ein einzelner Schlag vollständig erloschen.
- [Feuerzeuge, Brenner und Flammenwerfer](../../../src/forest_planet/tool_vfx/flames.rs) haben einen heißen Kern, eine transparente Hülle und unterschiedlich geformte Flammenzungen. Die Hauptform nutzt auf High jeweils 32 Längsabschnitte mit 13 Punkten je Querschnitt. Die Farbe entsteht aus den Oberflächennormalen und der Blickrichtung im [Fragmentshader](../../../assets/tool_vfx/paint.wesl). Der alte Atlas wird beim Zeichnen nicht mehr geladen.
- [Lava und Plasma](../../../src/forest_planet/tool_vfx/molten.rs) unterscheiden sich durch fließende Adern, Tropfen und Kruste beziehungsweise gewundene Stränge, Kern und umlaufende Kränze. E266 liefert später die vier fehlenden Projektilaktionen.
- Die bestehende Trefferprüfung gibt für sichtbare Dreiecke zusätzlich Punkt und Flächennormale aus. Am Boden folgt die Normale der örtlichen Steigung. Die [Geometrie](../../../src/forest_planet/tool_vfx/volume.rs) bleibt vor der Kontaktfläche. Aufprallzungen bewegen sich seitwärts und zurück zur sichtbaren Seite. Eine Wand liefert weder ein Wärmeereignis noch eine Gutschrift. Die Berechnungen für Reichweite, Kosten, Schneemenge und Werkzeugton bleiben beim bisherigen Spielsystem.

## Technische Abnahme

136 Rust-Tests im lokalen Spieleinstieg bestanden. Darunter sind die schräge Wand mit umgekehrter Dreiecksreihenfolge, die vom Shader verworfene Schneefläche, die räumliche Ausdehnung und die Prüfung aller Eckpunkte an einer schrägen Ebene für 14 Stufen und drei Qualitätsprofile. Der Test für die seitliche Auslenkung vergleicht jeden Brenner mit seiner eigenen freien Flammenspitze. Die schmale Sturmflamme besitzt eine kleinere Hülle als die übrigen Modelle.

Die [native Matrix](beta-3d.tsv) umfasst 518 protokollierte Spielbilder. Zehn reguläre Werkzeuge wurden im lokalen Sandbox-Modus gegen Schnee und an der Försterhütte geprüft. Während der Annäherung blieben Wärme und Buchungen an der Wand aus. Der Abstand vom Auge zur Wand sank bei den langen Werkzeugen von 1,155 auf 0,405 Meter. Der Doppelbrenner behielt zwei aktive Düsen. Alle zwölf Tonstarts trafen im selben Spielbild mit sichtbarer Geometrie und bestätigter Wirkung zusammen. Die vier Modellproben bleiben stumm und ändern die Welt nicht.

### Ton

Eine getrennte Prozessaufnahme der 3D-Startkopie `56391ab6` erfasste nur das Spiel per WASAPI. Die Aufnahme dauerte 36,61 s bei 44,1 kHz mit zwei Kanälen und 16 Bit. Es gab keine gemeldeten Unterbrechungen. Der [Abgleich mit den Werkzeugtönen](cues-3d.tsv) fand alle 12 Starts mit einer Verzögerung von 57,89 bis 66,63 ms gegenüber dem Spielkommando. Bei jedem Kommando war der Effekt im selben Spielbild aktiv. Die [Hörprobe](mix-3d.wav) enthält zehn Ausschnitte von je 1,6 Sekunden in Katalogreihenfolge, Mono, gemeinsamer Verstärkungsfaktor 8, 10 ms Blende an den Schnittkanten.

**Höreindruck.** Der Atem hebt sich kurz vom Wind ab. Beim Feuerstein sind drei getrennte harte Schläge hörbar. Das einzelne Anreißen des Feuerzeugs, das helle Rauschen der Sturmflamme und das tiefe Blubbern der Lava-Gun sind voneinander unterscheidbar. Die Aufnahme belegt keine Projektiltöne.

### Leistung

Die [Leistungsmessung](performance-3d.tsv) umfasst sechs native Läufe bei 1440 × 900. Der Median der GPU-Zeit für freies Zielen lag in den stabilen Messfenstern bei 7,65 ms auf High und 8,19 ms mit abgeschalteten Werkzeugnetzen. Das ist keine nachgewiesene Beschleunigung. Weitere Beta-Prüfungen liefen auf demselben Rechner. Der Vergleich innerhalb eines Prozesses zeigt die Streuung. Die Prozessspeicherwerte schließen den Start mit ein.

**Bekannter Hänger bei der Lava-Gun.** Beim ersten großen Flächentreffer nach mehreren kleinen Treffern dauerte Bild 537 auf High 2864,69 ms, davon 2852,51 ms im Zeitfenster der Bodenaktualisierung. Mit abgeschalteten Werkzeugnetzen waren es 2924,84 ms und 2909,21 ms. Dieses Zeitfenster enthält auch die Systemplanung. In beiden Fällen waren die Frostmaske, 21 Revisionen und 4,398936490854 m² identisch. Der Befund wurde dem Kernteam für E247 gemeldet. Die Frostlogik blieb unverändert.

## Wiederholen ohne Bildaufnahmen

Mit der lokalen Spiel-EXE und den dazu gestagten Runtime-Assets in einer frischen Ausgabe ausführen.

```powershell
./tools/tool_vfx/capture.ps1 -Exe ./eisplanet.exe -Assets ./runtime-assets -Proof ./probe-3d -Route beta -Quality high
python -B tools/tool_vfx/beta.py ./probe-3d
python -B tools/forest_preview_audio_probe.py --self-test
```

Für die Zeitmessung denselben Aufruf von `capture.ps1` mit separaten Ausgabepfaden verwenden. `bench` benötigt Off, Low und High, `bench_pair` High, `bench_hit` Off und High. [performance.py](../../../tools/tool_vfx/performance.py) prüft den Abschluss, die Bildfolge, die GPU-Abdeckung und die Gleichheit der Frostmasken. Die ursprünglichen Bilder im [Archiv](README.md) zeigen die abgelöste Fassung.

## Offene Abnahme

Auf Wunsch des Auftraggebers erfolgt die visuelle Bewertung der 3D-Fassung im Beta-Test. Es wurden keine neuen Vergleichsbilder angefertigt. Playtest-Feedback ausstehend. Die vier echten Projektilabläufe, die globale Anbindung und der gemeinsame Test mit zwei sichtbaren Spielern und Wiedereinstieg sind weiterhin offen. E260 bis E263 bleiben entsprechend offen.
