# Vom Eis zum Frühling. · From frozen to flourishing.

**Ergänzendes E312-Titelbild, ausschließlich intern.** Eisplanet ist Arbeitstitel. Diese Auswahl ergänzt das Motiv am vereisten Zweig. Sie ersetzt keine der bisherigen Dateien.

![Die grüne Herzspur mit deutschem Titel, englischem Titel und als reines Kamerabild.](kontakt.jpg)

## Motiv

Die Aufnahme `captures/herz07/f-0000630.png` zeigt einen herzförmigen Fleck freigelegten Grüns im Schnee. Das Herz entstand mit dem Sturmfeuerzeug in der regulären Aufnahme der Waldwelt. Im lokalen Protokoll `logs/herz07.log` folgen aufeinander 15 bestätigte Buchungen von 1200 bis 1214 zwischen den Bildern 509 und 587. Kamerasatz 630 trägt den Zähler 578. Die Bildzeile beschreibt diese kleine Spur. Der Ausschnitt belegt keine vollständige Verwandlung des Planeten.

Die Quelle ist ein nativ aufgenommenes Hochformat mit 1080 × 1920 Pixeln ohne HUD. Die [Quellenprüfung](quellen.py) vergleicht Bild und Manifest der Bank wald. Im Medienordner nennt `quellen/quellen.json` den Stand des internen Builds, den Aufnahmehash, den Kamerazähler und die Prüfsummen der verwendeten Quellen. Die Rohprotokolle verbleiben lokal.

Das Original ist in jeder Fassung vollständig sichtbar. Die Wortmarke sitzt über zwei Zeilen in Stationstinte und Blattgrün. Eine helle, schmale Kontur trennt die Buchstaben vom Schnee. Weder die Herzfläche noch der Schatten und der Schneerand wurden nachgezeichnet, retuschiert oder farblich verändert.

## Ausgaben

Medienordner `Eisplanet-Intern/03-short-thaw/cover/herz/`. Der [Dateiindex](manifest.json) enthält Maße, relative Pfade, Dateigrößen, SHA-256 und Prüfwerte.

| Fassung in `intern/` | Mit Arbeitstitel | Ohne Wortmarke |
| --- | --- | --- |
| Deutsch | `01-herz-de.png` | `01-herz-de-ohne-marke.png` |
| Englisch | `01-herz-en.png` | `01-herz-en-ohne-marke.png` |
| Textfrei | entfällt | `01-herz-clean.png` |

`master/01-herz.svg` enthält den vollständigen eingebetteten Frame, die Wortmarke und zwei Sprachpaare mit Kontur und Titel als Vektorpfade. `master/01-herz.ora` enthält dieselben sechs Ebenen als OpenRaster. Für einen Sprachwechsel jeweils Kontur und Titel gemeinsam umschalten. Die Wortmarke ist separat ausblendbar. Der Wortlaut, die Schriftgrößen und Positionen stehen in [layout.json](layout.json), die Ebenen in [gestaltung.py](gestaltung.py). Fira Sans Bold wurde mit dem lokalen SIL-OFL-1.1-Vermerk übernommen. Die Wortmarke stammt aus E318.

## Prüfung und sichtbare Grenzen

![Die Titel bleiben in der markierten Reserve. Bei konservativ simulierten Bedienflächen liegt die untere Spitze im dunklen Bereich.](beschnitt.jpg)

Beide Sprachen wurden mit und ohne Arbeitstitel bei 180 Pixeln Breite geprüft. Gegenüber dem ersten Satz bekam die obere Zeile im mittigen 1:1-Beschnitt zusätzlichen Abstand. Die Titelkontur beginnt jetzt 13 Pixel unter dem oberen Quadratrand auf Deutsch und 14 Pixel darunter auf Englisch. Im mittigen Quadrat fällt die Wortmarke vollständig weg. Die Proben für 3:4, 4:5 und das volle Hochformat enthalten die Marke. Der niedrigste gemessene Titelkontrast innerhalb der deckenden Buchstaben beträgt in allen gesetzten Varianten 8,54 zu 1.

Die interne Satzreserve reicht von x 96 bis 900 und y 269 bis 1248. Titel und Wortmarke liegen vollständig darin. **Die Herzspitze und ein Stück des rechten Rands reichen darüber hinaus.** Bei der simulierten Bedienoberfläche ist die Spitze teilweise verdeckt. In der Kontrollmessung fallen 337.936 von 352.585 grün erkennbaren Bildpunkten in die Satzreserve, rund 95,85 Prozent. Der Test zählt Pixel mit G größer als R plus 12 und R unter 200. Er beschreibt ausschließlich die Bildfarbe und ist keine Messung des Spielfortschritts. Die mintfarbene Markierung zeigt das größere Prüfrechteck für den exakten Pixelvergleich mit dem Ausgangsbild.

Der native Frame und der textfreie Export sind bytegleich. Das gesamte markierte Herzfeld stimmt in allen Fassungen pixelgenau mit der Quelle überein. Titel und Kontur wurden auch aus dem OpenRaster-Stapel separat zusammengesetzt und mit den Exporten verglichen. Dies ist eine lokale Sichtprüfung ohne Upload.

## Wiederholen

Aus dem Quellordner mit Python 3.11, Pillow 13.0.0, NumPy 2.4.6, fontTools 4.69.1, uharfbuzz 0.57.0, resvg-py 0.6.0 und FFmpeg 9.0.2. Für den ersten Aufruf werden das Capture-Arbeitsverzeichnis, die Bank wald, die Projektfonts und die E318-Medien benötigt. Für die weiteren Schritte genügen die lokal verpackten Quellen.

```powershell
$basis = 'F:/Eisplanet-Marketing-20261230'
$paket = Join-Path $basis 'Eisplanet-Intern/03-short-thaw/cover/herz'
$ff = 'E:/Studio/tools/ffmpeg.exe'
python -B quellen.py $basis $paket
python -B cover.py $paket --ffmpeg $ff
python -B pruefen.py $paket --ffmpeg $ff
python -B pruefen.py $paket --check
```
