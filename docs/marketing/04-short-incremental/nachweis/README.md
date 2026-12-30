# Werkzeugkäufe und zwei Fortsetzungen

Der [Prüfbericht](kette.md) verbindet den ersten Atem mit sieben regulären Werkzeugkäufen im lokalen ForestSurfaceV1-Solospiel. Der Startbetrag von 0,01 bezahlt den Atem. 7.828 bestätigte Flächenbuchungen auf 3.057 Aufnahmetakten ergeben 842,0783731671 m². Bei einem Spielgeld pro Quadratmeter und 838,71 Gesamtausgaben verbleiben 3,3783731671. Alle Werte beziehen sich auf die Aufnahmefolge bis einschließlich `eisern16`.

Die [Übersicht der Salden und Zeiten](salden.csv) ist für den Schnitt gedacht. Die [Prüfsummen](pruefsummen.csv) verbinden die originale Aufnahme, den Ereignisbeleg, das Bildverzeichnis und die zugehörige Solokopie. Das [englische Beiblatt](FACT-CHECK.md) fasst die zulässigen Aussagen zusammen.

## Nach dem Kauf des Flammenwerfers

`eisern17` und `angerdorf01` laden beide die unveränderte Solokopie von `eisern16`. Der erste neue Beleg hat in beiden Reihen die Nummer 7.829. Ab hier gehören die Flächen und Guthaben jeweils zu ihrem eigenen Spielverlauf. Die sieben weiteren Dorfaufnahmen und die Fahrt auf das erste große Guthabenziel dürfen nicht addiert werden.

| Fortsetzung | Neue Belege | Zusätzlich aufgetaut | Gesamtfläche am Halt | Guthaben am Halt | Spielzeit seit dem gemeinsamen Halt | Zusätzliche Prozesslaufzeit |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Fahrt bis eisern17](anschluss/1503/kette.md) | 3.001 | 1.500,4992292670 m² | 2.342,5776024341 m² | 1.503,8776024341 | 1.059,333333 s | 1.151,984 s |
| [Dorfplatz, Anger und Dorfrand](anschluss/dorf/kette.md) | 1.088 | 541,6860065600 m² | 1.383,7643797271 m² | 545,0643797271 | 586,333333 s | 681,907 s |

Auf der Fahrt erreicht das Guthaben erstmals mit Beleg 10.828 den Betrag von 1.503. Der nächste Beleg fällt in denselben Bildtakt 5.335. Am Halt in Takt 5.336 verbleiben 1.503,8776024341. Der Zeitpunkt ist über [Buchungen](anschluss/1503/buchungen.csv) und [Schwelle](anschluss/1503/schwellen.csv) belegt. Für diesen Zeitpunkt liegt kein Einzelbild vor. Die gespeicherte Summe belegt die Kaufkraft. Eine spätere Bestellung erfordert ihren eigenen Abbuchungsbeleg.

Die Dorfreihe führt von `angerdorf01` über `angerdorf01b`, `angerdorf01c`, `angerdorf02`, `angerdorf03` und `angerdorf02b` zu `angerdorf03b`. Die sieben Durchgänge nutzen dieselbe feste Kamera bei 960 × 540 Pixeln und ausgeblendetem HUD. Alle zehn Aufnahmetakte wurde ein Bild gespeichert. Die [Eingabe- und Kamerazuordnung](anschluss/dorf/dorf.csv) verbindet jede Folge mit ihrem tatsächlichen Vorgänger. Die [Einzelgutschriften](anschluss/dorf/buchungen.csv) sind mit den [Salden](anschluss/dorf/salden.csv) und [Prüfsummen](anschluss/dorf/pruefsummen.csv) abgeglichen. Der Betrag am Ende stammt ausschließlich aus der Spielabrechnung. Daraus lässt sich kein prozentualer Grünanteil des Dorfes ableiten.

Beide Fortsetzungen behalten Werkzeugstufe 7 und Gesamtausgaben von 838,71. Die Spalte `seconds_since_marker` zählt den zeitlichen Abstand zur Startmarke des jeweiligen Laufs in simulierten Sekunden. Überträge zwischen den Aufnahmen und die Prozesslaufzeiten stehen getrennt in den Salden. Die Buchungstabellen enthalten nur die neuen, normierten Beträge der jeweiligen Fortsetzung.

Die angezeigten Namen stammen aus `tools/studio/locale/catalog.toml` des geprüften Spielstands. Die Kontrolltabellen behalten die technischen Schlüssel des Feldbuchs bei. `feuerstock` bezeichnet „Feuerstein und Stahl“, `doppel_unkrautbrenner` bezeichnet „Doppelter Unkrautbrenner“.

## Was diese Aufnahmen zeigen

Die Aufnahmen verwenden die Assetbank `bots` auf dem früher integrierten Stand `cb18269055c43aba87b0616dcf756e516700c02a`, Seed 42 und einen Radius von 2.000 m. Die ersten beiden Aufnahmen liefen im externen Aufnahmebuild `bots`, alle weiteren in `hofbau`. Die beiden Builds haben unterschiedliche Prüfsummen. Der Quellstand des Spiels, die Assetbank und die fortgesetzte Karriere stimmen überein. Beide Manifeste kennzeichnen einen kompatiblen Aufnahmebuild mit getrennter Eingaberegie. Der Beleg umfasst das Solo-Feldbuch, den bezahlten Werkzeugeinsatz und die Käufe. Aussagen zur Stromversorgung, zu Fahrzeugen, Robotern, Koop und zur Laufzeit eines Release-Builds benötigen eigene Belege.

Die beiden ersten Kaufquittungen wurden bei einer Aufzeichnung mit acht Takten pro Sekunde erfasst. Bei Feuerstein und Stahl sowie beim Feuerzeug liegen Stichproben vor und nach der Bestätigung vor. Das jeweilige exakte Ereignis stammt aus der Spielquittung. Für Sturmfeuerzeug, Bunsenbrenner, beide Unkrautbrenner und Flammenwerfer liegen die Bestätigungsbilder im nativen Hochformat mit 1.080 × 1.920 Pixeln und 30 Bildern pro Sekunde vor. Der Prüfer zeigt die entsprechenden Dateibildnummern im [Kaufbericht](kette.md#am-feldbuch). Vorhandene Bilddateien bilden einen technischen Nachweis. Die Sichtprüfung der Lesbarkeit erfolgt am tatsächlichen Schnitt.

## Reproduzieren

`$medien` bezeichnet den übergebenen externen Ordner mit den Kampagnenpaketen. Das Programm benötigt Python 3.11 oder neuer und verwendet ausschließlich die Standardbibliothek. Der normale Prüflauf liest die eingefrorenen Quellen und vergleicht seine Ergebnisse mit den beiliegenden Tabellen. Er öffnet keinen aktiven Spielstand, startet kein Spiel und schreibt keine Daten.

```powershell
$beleg = "docs/marketing/04-short-incremental/nachweis"
python -B "$beleg/pruefen.py" "$medien/02-capture"
python -B "$beleg/tests.py" "$medien/02-capture"
```

Der Standardlauf prüft den gemeinsamen Anfang, die Fahrt bis `eisern17` und die Dorfreihe. Dabei werden 20 unterschiedliche Aufnahmen mit 2.012 Originalbildern geprüft. Der folgende Befehl erzeugt die Berichte und Tabellen im Verzeichnis des Skripts sowie in `anschluss/1503` und `anschluss/dorf` neu. Die Prüfung muss vollständig durchlaufen, bevor die Ausgabe beginnt.

```powershell
python -B "$beleg/pruefen.py" "$medien/02-capture" --schreiben
```

Mit `--dorf` wird nur die Dorfreihe einschließlich des gemeinsamen Anfangs geprüft. `--ziele eisern17` prüft entsprechend nur die Fahrt. Mit `--stufe7 eisern15 eisern16` lässt sich der gemeinsame Kaufbeleg gesondert prüfen. Ein gültiger Abschluss erfordert dieselbe nächste Stufe und eine echte Quittung über 500.

### Getrennte Folgeaufnahmen

Mit `--ziele` können anschließend gespeicherte Aufnahmen mit dem Flammenwerfer geprüft werden. Der erste angegebene Take muss die Fortsetzung der Kaufkette mit einer Zielvorgabe von 1.503 Spielgeld sein. Danach können 3.003 und 3.603 einzeln gespeichert werden. Alternativ kann die nächste Fahrt direkt das Speicherziel 3.603 haben. Die Reihenfolge und die Vorgänger-Prüfsummen sind verbindlich. Bei jedem Ziel müssen das Guthaben tatsächlich erreicht, die neu bearbeitete Fläche positiv, das Werkzeug unverändert und die archivierte Solokopie neu gespeichert sein. Die Ausgabe für das jeweils letzte bestätigte Ziel landet unter `anschluss/1503/`, `anschluss/3003/` oder `anschluss/3603/`. Dadurch bleibt die Kaufkette unverändert. Separate Abzweige für Fahrzeuge und Roboter benötigen eigene Belege.

Bei einem direkten Anschluss auf 3.603 prüft das Programm auch den erstmaligen Übertritt von 3.003 anhand der dafür verantwortlichen Flächenbuchung. `schwellen.csv` trennt die erste Buchung je Schwelle vom späteren Halt und benennt das jeweils tatsächliche Speicherziel. Eine vorab überquerte Schwelle begründet keinen zusätzlichen Spielstand. Ein Fahrzeug- oder Roboterkauf braucht eine gesonderte Aufnahme ab einem tatsächlich gespeicherten Stand.

Im folgenden Aufruf ist `$ziele` eine Liste der tatsächlich erfolgreich archivierten Aufnahmenamen. Für einen einzigen Anschluss reicht eine Liste mit einem Eintrag. Der Beleg für ein weiteres Ziel umfasst alle vorherigen Aufnahmen in dieser Reihenfolge.

```powershell
python -B "$beleg/pruefen.py" "$medien/02-capture" --ziele @ziele --schreiben
python -B "$beleg/pruefen.py" "$medien/02-capture" --ziele @ziele
```

## Welche Gleichungen geprüft werden

1. **Aufnahme und Fortsetzung.** In jedem Verzeichnis `02-capture/raw/<Aufnahme>` prüft das Programm `index.json` gegen die Bytes von `take.json` und `frames.csv`. Die Prüfsumme `source_sha256` im Index bezeichnet die Datei `take.json`. Gleichnamig im Take bezeichnet sie den übernommenen Spielstand. Ab der zweiten Aufnahme müssen der Quellname und diese Prüfsumme zum **unmittelbar vorherigen** gespeicherten Stand passen. Jede neue `checkpoint_sha256` muss sich ändern und der eingefrorenen Filmkopie unter `02-capture/solo` entsprechen. Für Stufe 6 ist allein die regulär gespeicherte Wiederholung `eisern14b` in der Kette enthalten.
2. **Bild und Herkunft.** Jede gelistete PNG-Datei wird auf Größe, Bildformat, Abmessungen, Dateinummer und SHA-256 geprüft. Das Programm vergleicht Aufnahmetakt und Abtastschritt, Build-Metadaten, die archivierten Regiequellen unter `02-capture/build` und die Assetliste unter `02-capture/banken/bots`. Die gespeicherte Kennung des verwendeten Programms wird mit der festgehaltenen SHA-256-Kennung verglichen. Für die externe Ausgabe werden weder Programmdateien noch ungekürzte Spielprotokolle benötigt.
3. **Fläche und Geld.** Die strukturierten Zeilen in `ereignisse.txt` müssen ohne Lücke Beleg 1 bis 7.828 bilden und je nach Fortsetzung bis 10.829 oder 8.916 weiterlaufen. Geprüft werden Spieler 0, das bezahlte Werkzeug, positiver Flächenzuwachs, kumulierte Fläche und tatsächlich verbuchter Betrag. Aus den Start- und Werkzeugpreisen in `assets/balancing.toml` des genannten Stands folgen das anfängliche Guthaben und der jeweils nächste erwartete Preis. Zusätzlich werden alle verfügbaren Zwischenstände und Straßenmessungen mit dem laufenden Saldo abgeglichen.
4. **Kauf.** Auf das Öffnen des Feldbuchs folgen die sichtbare Preisprüfung, die Bestellung und die Bestätigung von Besitz und Auswahl. Fläche und Belegnummer müssen am Kauf gleich bleiben. Der Preis muss genau der Erhöhung der Ausgaben und der Verringerung des Guthabens entsprechen. Die Ausgabe trennt den Bestellzeitpunkt von der späteren Besitzkontrolle.
5. **Genauigkeit.** Das Programm rechnet dezimal. Die einzeln ausgewiesenen Flächen und Gutschriften sind auf zehn Stellen gerundet, die Zwischenstände auf acht. Bei Beleg 5.608 beträgt der Unterschied zwischen einzeln gerundetem Zuwachs und einzeln gerundeter Gutschrift 0,0000000001. Die Gutschrift entspricht dort exakt der Differenz beider kumulierter Werte. Bis zum letzten Kauf bleibt die Summe der gerundeten Gutschriften um 0,0000000002 unter der fortgeschriebenen Fläche. Die Toleranzen in [pruefen.py](pruefen.py) ergeben sich aus der Rundung jeder einzelnen Zahl. Der Prüfer vergleicht zusätzlich jeden Zwischensaldo mit dem kumulierten Stand.

## Spielzeit, Aufnahme und Ladepausen

`clock` zählt die lokalen Bildtakte des Aufnahmeprogramms und beginnt in jedem Lauf neu. `CAMERA MARK` gibt den ersten spielbaren Bezugspunkt an. `frame` und `sim` gehören zur bestätigten, weitergeführten Welt. Der Prüfbericht zählt pro Abschnitt die Takte zwischen Startmarke und `HOLD` und teilt sie durch die eingestellten 5, 8 oder 30 Takte je Sekunde. Eine einzelne Aufnahme kann mehrere echte Flächenbuchungen im selben Takt enthalten.

Nach dem Halt läuft die Welt bis zum Speichern noch kurz weiter. Die 314 zusätzlichen Welttakte zwischen den zwölf Abschnitten lassen sich mit der Taktfrequenz des jeweils vorherigen Laufs auf 20,375 s zurückführen. Zusammen mit 1.409,158333 s innerhalb der gemessenen Abschnitte ergibt das 1.429,533333 s Weltzeit am letzten Halt. Die letzte Kaufbestätigung liegt bei 1.429,366666 s. Der letzte Speichervorgang folgt erst danach.

Die Laufzeiten `wall_s` summieren sich auf 1.844,086 s. Sie enthalten Start, Laden, Rechnen, Aufnehmen, Speichern und Beenden der zwölf Prozesse. Wartezeiten **zwischen** diesen Prozessen fehlen in der Summe. Die vorliegenden Dateien weisen die reine Ladezeit nicht separat aus. Bei festem Spieltakt kann die Welt schneller oder langsamer als die reale Uhr laufen. Die Differenz zur Weltzeit erlaubt deshalb keine Aussage über die Länge der Ladepausen. Auch die Zahl der abgelegten Bilder liefert bei einer Stichprobe alle 24, 40 oder 100 Takte keine vollständige Spieldauer. Der Short verdichtet diese Karriere im Schnitt.
