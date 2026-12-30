# Bei uns brennt noch Licht. · We left a light on.

**E316 · Interner Vorschlag für Kurzfilm 05.** Eisplanet ist Arbeitstitel. Beide Motive zeigen reguläre Aufnahmen auf dem Waldplaneten. Sie bleiben eigenständig neben der gesonderten Innenraumstudie.

![Der Kamin der Fischerhütte aus der Gastperspektive mit Titeln in Deutsch und Englisch und als Original.](kontakt.jpg)

## A · Am Kamin

Der Blick geht über die verschneite Schwelle zum Kamin. Eine rote Schneeflocke auf einem Holzschild, die Flammen und der runde Teppich liegen auf einer Achse. Die Schrift folgt dem Bogen der Kaminöffnung. Das Orange der unteren Zeile wird nach unten heller und greift das Holzfeuer auf. Der Schatten unter der Schrift endet oberhalb der Flammen.

**Bildbeschreibung DE** · Durch eine offene Tür sieht man ein Feuer in einem steinernen Kamin. Auf den Holzdielen davor liegt ein runder Teppich. Vor der Tür liegt Schnee.

**Image description EN** · A fire burns in a stone fireplace beyond an open doorway. A round rug lies on the wooden floor. Snow covers the ground outside.

## B · Der Weg zum Licht

![Giebel, offene Tür und Weg vor der Hütte bei Abendlicht in beiden Sprachfassungen sowie das Original.](kontakt-b.jpg)

Ein runder Lichtpunkt im Giebel zieht den Blick nach oben. Der zweite sitzt neben der offenen Tür. Unten trifft der braune Weg auf dunkles Gras und Schneereste. Die breite Titelkurve liegt auf dem Dachfirst. Die dunkelgrüne Kontur trennt die helle Schrift vom Schnee. Im einzeiligen Entwurf war der deutsche Satz am Telefon zu klein. Gegenüber der helleren Seitenansicht bei Tag blieben Tür und Licht im Abendbild deutlicher zu erkennen.

**Bildbeschreibung DE** · Eine Holzhütte mit zwei hellen runden Fenstern und offener Tür steht am Weg. Auf dem Dach liegt Schnee. Zwischen Schnee und Weg kommt dunkelgrünes Gras zum Vorschein.

**Image description EN** · A log cabin with two bright round windows and an open door stands by the path. Snow covers the roof. Dark green grass shows between the snow and the path.

## Quellen und Aussage

**A** · Die Quelle `02-capture/raw/zwei10-guest/f-0001025.png` zeigt den Gastblick in einer lokal aufgenommenen Sitzung im kompakten V12-Profil. In Bild 490 ist während der Kamerafahrt das blaue Fischschild am Giebel zu sehen. Die Aufnahme läuft mit 30 Bildern pro Sekunde in nativem Hochformat bei 1080 × 1920 Pixeln. Start des gemeinsamen Abschnitts ist bei Takt 285. Die Kontrollpunkte bei 1020 und 1049 stimmen in Welt, Maske und Buchungsstand 13 überein. Das Titelmotiv liegt dazwischen.

Die Bank `wald` und die interne Kompatibilitätsfassung `korn` gehen auf `546b4eb0` zurück. Die Originalaufnahme entstand ohne HUD und ohne die separate Innenraumprobe. Die Textzeile beschreibt das sichtbare Licht. Sie verspricht weder eine betretbare Wohnung noch eine Aktion am Kamin. Der Quellenimport vergleicht Bild und Aufnahmeprotokoll mit dem getrennten E311-Archiv. Rohlogs bleiben lokal.

**B** · `02-capture/raw/spurabend2/f-0000407.png` zeigt den Abend bei der Wegkreuzung. Die Kamera übernimmt den gespeicherten Stand aus `angerdorf03b`. Nach dem Kauf des Flammenwerfers in `eisern16` folgen sieben gespeicherte Spielabschnitte. Das Prüfprogramm vergleicht bei jedem Wechsel die Prüfsumme des übernommenen Spielstands mit dem Ende des vorherigen Abschnitts. Es weist 1088 aufeinanderfolgende Flächenbuchungen mit diesem Werkzeug nach, von 7829 bis 8916. Der Endstand stimmt mit dem Kameraprotokoll überein. Die Buchungen gelten für die gesamte bearbeitete Fläche. Der Bildausschnitt zeigt einen Teil davon.

Der Dreh nutzt `hofbau` mit der Bank `bots` auf `cb182690`, ebenfalls eine interne Kompatibilitätsfassung. Er lief mit 30 Bildern pro Sekunde, nativ 1080 × 1920 und ohne HUD. Die Aufnahme endet mit 22 identischen Bildern. Das erste davon ist Bild 407. Die beiden Titelmotive stammen aus unterschiedlichen Sitzungen.

## Dateien

Im Ordner `Eisplanet-Intern/07-shorts-cozy/heimlicht/cover/` enthält `intern/` die zehn fertigen PNGs. Der [Dateiindex](manifest.json) enthält Maße, relative Pfade, Bytezahlen und Prüfsummen.

| Dateianfang | Deutsche und englische Fassung | Ohne Marke | Original |
| --- | --- | --- | --- |
| `05-heimlicht` | `-de.png`, `-en.png` | `-de-ohne-marke.png`, `-en-ohne-marke.png` | `-clean.png` |
| `05-heimlicht-b` | `-de.png`, `-en.png` | `-de-ohne-marke.png`, `-en-ohne-marke.png` | `-clean.png` |

`master/` enthält je Motiv ein SVG und eine OpenRaster-Datei mit den acht getrennten Ebenen für Kamera, Randlicht, Schriftgrund, Marke und je zwei Ebenen pro Sprache. Beim Sprachwechsel Kontur und Titel der gewünschten Sprache gemeinsam einblenden und das andere Paar ausblenden. Die Ebene für die Marke lässt sich unabhängig schalten. Für das textfreie Original nur „Originalaufnahme“ sichtbar lassen. Der Text und die Zeilenkurven liegen in [layout.json](layout.json), die Konturen und Verläufe in [gestaltung.py](gestaltung.py). [satz.py](satz.py) setzt die Bildtitel mit der mitgelieferten Schrift als Vektorpfade.

## Sichtung und Technik

![Prüfmasken und mittige Ausschnitte des Kamins in beiden Sprachen.](beschnitt.jpg)
![Prüfmasken und mittige Ausschnitte der Hütte in beiden Sprachen.](beschnitt-b.jpg)

Die interne Reserve der Reihe reicht von x 96 bis 900 und von y 269 bis 1248. Die Prüfansichten in `sicher/` simulieren verdeckte Bedienbereiche und die mittigen Beschnitte 1:1, 3:4 und 4:5. Beim Quadrat entfällt die Marke oberhalb des Ausschnitts. Die Titel, das Feuer in A und die runden Fenster in B bleiben sichtbar. Die simulierte Bedienleiste verdeckt in B einen Teil des Weges. Die Telefonproben in `sichtung/` wurden bei 360 und 180 Pixeln Breite in beiden Sprachen verglichen. Dies ist eine Simulation ohne Plattformtest.

Der unabhängige Ebenenabgleich prüft alle zehn Ausgaben. Die markierten Bereiche um Feuer und Holzscheite in A sowie Fenster und Tür in B bleiben pixelgleich zum Kamerabild. Für B vergleicht das Prüfprogramm zusätzlich das gesamte Bild ab y 714 bis zur unteren Kante. Das schließt Weg und Wiese ein. Beide textfreien PNGs sind einschließlich Kodierung bytegleich zum Original. Der kleinste gemessene Kontrast im Buchstabenkern gegenüber der Kontur beträgt 7,124 zu 1 bei A und 7,585 zu 1 bei B.

## Material und Nachbau

Die Wortmarke ist die handgezeichnete helle E318-Fassung. Fira Sans Bold stammt aus den Projektmitteln. Die Originalschrift, ihr SIL-OFL-1.1-Vermerk und der Herkunftsnachweis liegen unter `quellen/schrift/`. Die Herkunft des Spielmaterials ist unter `02-capture/herkunft/` dokumentiert. Keine Tonspur. Ausschließlich interne Sichtung. Keine Freigabe zur Veröffentlichung, Weitergabe oder Werbeschaltung.

Zum Neuaufbau in einer Arbeitskopie das Verzeichnis mit den [Programmen](cover.py) öffnen. [quellen.py](quellen.py) benötigt nur beim erneuten Import den lokalen Aufnahmebestand. Der übrige Neuaufbau nutzt den mitgelieferten Quellordner. Der letzte Aufruf prüft die Dateiliste und die Prüfsummen.

```powershell
$basis = 'F:/Eisplanet-Marketing-20261230'
$paket = "$basis/Eisplanet-Intern/07-shorts-cozy/heimlicht/cover"
$ffmpeg = 'E:/Studio/tools/ffmpeg.exe'
python -B quellen.py $basis $paket
python -B cover.py $paket --ffmpeg $ffmpeg
python -B pruefen.py $paket --ffmpeg $ffmpeg
python -B pruefen.py $paket --check
```

Geprüft mit CPython 3.11.18, resvg-py 0.6.0, Pillow 13.0.0, NumPy 2.4.6, fontTools 4.69.1, uharfbuzz 0.57.0 und FFmpeg 9.0.2.
