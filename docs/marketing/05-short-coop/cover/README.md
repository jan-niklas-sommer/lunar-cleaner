# Zwei Spuren. Eine Hütte.

**E314 · Internes Titelbild im Hochformat, 30.12.2026.** „Eisplanet“ ist ausschließlich Arbeitstitel. Zwei reale Spielperspektiven füllen das Bild. Der kupfergrüne Bogen trennt beide Kameras sichtbar. Die orange Kapuze sitzt direkt unter dem Giebel, die violette höher auf der anderen Seite. So bleiben die zwei Personen auch in einer sehr kleinen Vorschau unterscheidbar.

![Titelbild für den Koop-Kurzfilm in beiden Sprachen, textfrei und mit ausblendbarer Wortmarke.](kontakt.jpg)

## Ausgaben und Bearbeitung

Medienordner `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/05-short-coop/cover/`. Der [Index](manifest.json) enthält für jede Datei den relativen Pfad, SHA-256 und Größe. Alle fünf PNGs in `intern/` haben 1080 × 1920 Pixel.

| Fassung | Mit Arbeitstitel | Ohne Marke |
| --- | --- | --- |
| Zwei Spuren. Eine Hütte. | `coop-de.png` | `coop-de-ohne-marke.png` |
| Two paths. One cabin. | `coop-en.png` | `coop-en-ohne-marke.png` |
| Textfrei, ohne Titelschatten | entfällt | `coop-clean.png` |

`master/coop.svg` enthält beide Originalbilder und vektorisierten Satz. `master/coop.ora` enthält neun einzeln schaltbare Ebenen. Für Englisch „Titel · DE“ ausblenden und „Titel · EN“ einblenden. Die Marke lässt sich über „Arbeitstitel · Eisplanet“ separat entfernen. Für die textfreie Variante zusätzlich die beiden Titel und „Schatten unter dem Satz“ ausschalten. Der Wortlaut, die Zeilenpositionen, die Farben und die Trennkurve stehen in [layout.json](layout.json). [satz.py](satz.py) setzt die Pfade neu. [gestaltung.py](gestaltung.py) enthält die Masken und Lichtverläufe.

## Bildnachweis

Die zwei Bilder stammen aus demselben internen V12-Durchgang `zwei02`. Die Kamera des Gasts sieht den orangefarbenen Parka, die des Hosts den violetten. Gezeigt wird der Moment `meet` je 653 Bilder nach dem lokalen `DUO START`. An den vier benachbarten Prüfpunkten stimmen Welt, Frostmaske, Sequenz 13 und Fläche 0,0953160973 m² überein.

| Seite | Vollständiges Original in der Aufnahmeablage | Lokaler Beleg | Start und Prüfpunkte |
| --- | --- | --- | --- |
| Links | `captures/zwei02-guest/f-0000942.png` | `logs/zwei02-guest.log` | 289 · 930 und 960 |
| Rechts | `captures/zwei02-host/f-0001128.png` | `logs/zwei02-host.log` | 475 · 1110 und 1140 |

[quellen.py](quellen.py) gleicht das Profil, die Zeitfenster und den Spielstand ab. Die beiden Originale liegen unverändert unter `quellen/V12/`. Die privaten Rohlogs bleiben lokal. Beide Kameras wurden in Originalgröße versetzt und entlang der Naht beschnitten. Den freien oberen Rand der rechten Bildhälfte füllt ein 129 Pixel hoher, im Himmelsfarbton gehaltener Rand unter dem Verlauf. Es gibt keine ausgeschnittenen Figuren, neu gezeichnete Spielszenen oder zusätzliche Spieloberfläche. Die geteilte Ansicht ist ein redaktionelles Titelbild. Sie belegt weder einen Splitscreen-Modus noch eine Abnahme auf zwei physischen Rechnern.

## Sichtung und technische Kontrolle

Der obere Verlauf verdunkelte in der ersten Fassung das rechte Visier. Jetzt endet er schon bei y 269 oberhalb der Kapuze. Die unterschiedliche Beleuchtung der beiden Brillen kommt aus den Originalen. In allen fünf Ausgaben stimmen die beiden Visierfelder und das Giebelfeld pixelgenau mit den Quellen überein. Das wurde nach dem Export anhand der drei mintfarben markierten Ausschnitte geprüft. Die leichte Drehung der Zeilen hält die Aufschrift zwischen den Köpfen und den Jackentaschen. Die englische Oberlänge im „h“ hat nach dem zweiten Satzdurchlauf Luft zur Marke.

![Simulierte Randbereiche, Vergleich der beiden Brillen und der Hüttenfront, zusätzlich mittige quadratische und hochformatige Beschnitte.](beschnitt.jpg)

Beide Sprachen und die textfreie Fassung bei 360 und 180 Pixeln Breite gesichtet. Die Buchstaben bleiben auch im Quadrat vollständig sichtbar. Der enge quadratische Ausschnitt beschneidet das Dach und die rechte Kapuzenspitze. Beide Brillen und das runde Giebelfenster bleiben sichtbar. Die Masken in `sicher/` simulieren Randflächen anhand der tatsächlichen Exporte. Es gab keinen Upload oder Test im Plattformkonto.

Als Belastungsprobe dienen die Abstände aus [Metas Leitfaden für Story-Bilder](https://en-gb.facebook.com/business/ads-guide/update/image/instagram-story/outcome-leads/mobile-app?locale=en_GB), abgerufen am 30.12.2026. Mit 14 Prozent oben, 35 Prozent unten, 6 Prozent seitlich und der zusätzlichen E310-Reserve ergibt sich für Satz und Kernmotiv x 96–900, y 269–1248. Der deutsche Titel belegt x 119–869 und y 980–1227, der englische x 166–857 und y 965–1226. Die lokalen Kontrastminima der beiden Titel betragen 6,489 und 6,528 zu 1. Gemessen wurde die relative sRGB-Helligkeit an Buchstabenkernen mit Alpha ab 250 gegenüber dem Verlauf unmittelbar unter der Schrift.

Die deutsche SVG-Ansicht stimmt pixelgenau mit dem PNG überein. Die unabhängige Rekonstruktion aus den ORA-Ebenen weicht über alle Fassungen im Mittel je RGB-Kanal um höchstens 0,183 von 255 ab. Die größte lokale Rundungsdifferenz beträgt zwei Stufen. Die kleinen Ansichten, Beschnitte und die beiden großen Prüfbögen liegen unter `sichtung/` und `sicher/`.

## Quellen und Neuaufbau

Projektaufnahmen und handgezeichnete Wortmarke aus E318. Fira Sans Bold von Mozilla Foundation und Telefónica S.A. aus dem Projektbestand, ursprünglich `bevy_feathers` 0.20.0. Originalschrift, SIL OFL 1.1 und Herkunft stehen unter `quellen/schrift/`. Keine Tonspur. Ausschließlich interne Prüfung. Die Freigabe von Name, Veröffentlichung und Werbenutzung bleibt offen. Playtest-Feedback ausstehend.

Für die erste Integritätsprüfung reicht die vorhandene Lieferung. Zum erneuten Rendern die letzten beiden Befehle in einer Arbeitskopie im Verzeichnis dieser Anleitung ausführen. [cover.py](cover.py) benötigt dafür die mitgelieferten Originale unter `quellen/`. [pruefen.py](pruefen.py) aktualisiert Prüfbögen und Index. Die Quelldateien sind zusätzlich unter `bearbeitung/` enthalten.

```powershell
$paket = 'F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/05-short-coop/cover'
$ffmpeg = 'E:/Studio/tools/ffmpeg.exe'
python -B pruefen.py $paket --check
python -B cover.py $paket --ffmpeg $ffmpeg
python -B pruefen.py $paket --ffmpeg $ffmpeg
```

Der ursprüngliche Quellenimport verwendet `python -B quellen.py F:/Eisplanet-Marketing-20261230 $paket` und benötigt den lokalen Aufnahmebestand. Geprüft mit CPython 3.11.18, resvg-py 0.6.0, Pillow 13.0.0, NumPy 2.4.6, fontTools 4.69.1, uharfbuzz 0.57.0 und FFmpeg 9.0.2.
