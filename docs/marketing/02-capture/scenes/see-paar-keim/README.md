# Zwei Blicke auf dieselbe Stelle

[Host](host/rail.tsv) und [Gast](guest/rail.tsv) nutzen den [regulären Doppelstart](../../director/duo.md) mit Compact-Profil und Seed 42. Jede Tabelle führt nur die externe Filmkamera des zugehörigen Clients. Eingaben, Erwärmung, Entfernung, Abrechnung und die Darstellung des Gegenübers erfolgen im laufenden Spiel. Die Aufnahmen zeigen keinen frei bedienbaren Kameramodus. Die Tabellen enthalten weder Bewegungs- noch Wärmedaten.

Beide Prozesse mit 30 fps, 1.080 × 1.920 Pixeln, ausgeblendeter Oberfläche, `--setting ON_SLATE 1` und dem normalen `FOLLOW=0` starten. [pair.py](../../pair.py) wählt beim Aufruf mit `--recipe scenes/see-paar-keim` automatisch den Unterordner `host` bzw. `guest`. Beim Start aus der externen Medienablage den vollständigen Pfad zum Rezept angeben. Beide erhalten dasselbe neue leere Verzeichnis für die Startzeichen. Die Bilder je Prozess mindestens 20 Bilder vor der gemeinsamen Freigabe aufzeichnen. Der Zeitnullpunkt jeder Tabelle ist das jeweilige `CAMERA SLATE` im Protokoll des Clients.

| Abstand in Bildern | Sichtziel |
| --- | --- |
| bis +70 | Erster grüner Fleck aus zwei steilen Blickwinkeln. Grundlage sind `zwei02-host` 475 und 506 sowie `zwei05-guest` 307 und 350. |
| +71 bis +122 | Gegenschuss auf den Boden nahe dem Gast. |
| +123 bis +390 | Kameras folgen der jeweils anderen Figur auf dem Weg zum Dorf. |
| +391 bis +522 | Boden vor der ersten Figur am Haus. |
| +523 bis +622 | Boden vor der zweiten Figur am Haus. |
| ab +623 | Beide Figuren treffen sich vor der Hütte. Der Bildausschnitt lässt oben Platz für die spätere Beschriftung. |

Die fünf harten Perspektivwechsel sind beabsichtigt. Für die Endmontage nur sichtbar gelungene Abschnitte verwenden. Ein positiver Flächenwert im Spiel beweist keine sichtbare grüne Stelle im jeweiligen Ausschnitt.

## Interner Direktvergleich

[vergleich.py](vergleich.py) nimmt zwei unveränderte PNG-Folgen, paart exakt das Bild mit demselben Abstand zum jeweiligen `CAMERA SLATE` und prüft das dekodierte Ergebnis auf vollständige 30-fps-Zeitstempel. Jeder Blick wird für die Sichtprüfung auf 540 × 960 Pixel verkleinert. Links steht der Host, rechts der Gast. Die MP4 enthält weder Ton noch Text. Die Probe belegt die relative Bildzählung. Der tatsächliche Empfang einer Netzwerkänderung kann je Client später eintreten.

Aus diesem Ordner mit Python, PyAV, OpenCV und NumPy aufrufen. Das neue MP4-Ziel liegt im privaten Prüfbereich außerhalb von Git.

```powershell
python vergleich.py $Medienordner zwei08 $NeuePruefdatei --first -20 --last 950
```

Der erste und der letzte Abstand zählen mit. Es werden keine Bilder nachgezogen, ausgelassen oder durch ein Standbild ersetzt. Bei fehlenden Bildern bricht der Vergleich ab.

## Sichtung von zwei08

Spielrevision `546b4eb0`, Assetpaket `wald` und Build `korn` mit [den dokumentierten Prüfsummen](../see-wege/sichtung.md). V12, Seed 42, `clear-ice-day`. Beide archivierten Tabellen stimmen mit den hier verlinkten Quellen überein. `DUO START` und `CAMERA SLATE` liegen beim Host auf 460 und beim Gast auf 294. Der erste Grünpunkt stammt vom Host. Beide Clients sehen die Veränderung.

| Abstand | PNG Host | PNG Gast | Beobachtung |
| --- | ---: | ---: | --- |
| −1 | 459 | 293 | Durchgehende Schneedecke in der Mitte. |
| 0 | 460 | 294 | Auf beiden Seiten erscheint ein runder grüner Fleck. |
| +31 | 491 | 325 | Die Öffnung wächst. In der Sicht des Hosts verläuft sie längs, in der des Gasts quer. |
| +55 | 515 | 349 | Beide Perspektiven zeigen die offene Stelle mit Schnee am Rand. |
| +123 | 583 | 417 | Beim ersten Bild nach dem Schnitt fällt insbesondere rechts ein kurzer Größensprung auf. Erst ab +125 verwenden. |
| +374 | 834 | 668 | Die Figur im lila Parka hat sich gedreht. Beide sind jetzt frontal zu sehen. |
| +904 | 1.364 | 1.198 | Fenster und Feuer links hinter dem lila Parka. Die Brillen liegen ungefähr auf Höhe 563 bzw. 548 von 1.920 Pixeln. |

Die beiden ersten bestätigten Flächenstände betragen 0,0099780642 und 0,0155087042 m². Bei den Prüfmarken H480/G300 und H510/G330 stimmen Welt, Sequenz und Frostprüfsumme jeweils überein. Beide Endmarken melden 0,1052918976 m². Für den Auftakt den gemeinsamen Abschnitt −12 bis +69 verwenden. Für das ruhige Schlussbild eignen sich +853 bis +946. Während des Gehens zeigen die Schuhe in der Gegenansicht wenig abwechselnde Bewegung. Längere Einstellungen auf die Füße wirken dadurch gleitend.

**Weglassen.** In den Abschnitten +71 bis +122 und +391 bis +622 sind Schnee, Schatten und stellenweise Schuhe zu sehen. Eine weitere grüne Fläche lässt sich dort nicht belegen. Die [nächste Kamera](../see-paar-blick/README.md) bleibt stattdessen auf den beiden Figuren.

**Interne Probe.** `qa/duo8/zwei08.mp4`, 971 Bildpaare aus H440–1410 und G274–1244, SHA-256 `b8bc815435ffd322de08fc3686b8593387056465293d9a1cdc73f13224079368`. Vollständig dekodiert und auf Bildfolge geprüft. Sichtung anhand von Originalbildern und Übersichten beider Ansichten. Der stumme Vergleich ist ein Arbeitsmittel zur Schnittwahl.
