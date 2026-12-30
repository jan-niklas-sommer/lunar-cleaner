# Ein Platz am Ofen. · Eine ganze kleine Welt.

**E316 · Interne Titelbilder für die Shorts 05 und 06, 30.12.2026. „Eisplanet“ ist ausschließlich Arbeitstitel.** Beide Motive verwenden jeweils ein vollständiges natives Hochformatbild. Für die Textfassung kommen der Satz, die abnehmbare Marke und dezente Lichtverläufe hinzu. Das Bildfeld bleibt unverändert. Die zwei textfreien Ausgaben sind bytegenaue Kopien der Originale.

![Zwei Reihen mit den deutschen und englischen Titelbildern und den jeweiligen unveränderten Aufnahmen. Unten die markenfreien Miniaturen.](kontakt.jpg)

## Auswahl und Herkunft

**05 · Ein Platz am Ofen. / By the fire.** Die Katze legt beim Putzen eine Pfote an die Wange. Die geschlossenen Augen und die kleine Bewegung geben den Ausschlag gegenüber der Rückenansicht am Feuer. Der Ofen selbst bleibt in dieser Einstellung außerhalb des Bildes. Die warme Kontur des Satzes nimmt die Farbe der Holzwand auf. Im Englischen bleibt „By the fire.“ in einer Zeile, damit sich das „y“ und die Oberlänge des „f“ nicht berühren.

**05 ist eine interne Wohnraumstudie.** Das echte Tiermodell ist im nativen Heim-Innenraum der separaten `--gesamtprobe` aufgenommen. Es stammt aus keiner bezahlten Runde und ist für den Store gesperrt. Die Aufnahme belegt ausschließlich das gezeigte Modell und seine Putzbewegung. Sie verspricht weder eine betretbare Wohnung in der Spielrunde noch eine Interaktion mit der Katze. Der gewählte Frame `captures/cat-wash-p02/f-0000419.png` gehört zum Eintrag `CAT STUDY` mit `mode=catwash`, `clock=419`, `room_s=34.967` und `source=complete_internal` in `logs/cat-wash-p02.log`.

**06 · Eine ganze kleine Welt. / A whole little world.** Links rahmt eine verschneite Tanne die Hütte. Der Schatten im Hang führt zum Eingang. Die fernere Waldansicht aus der Birkenaufnahme hätte die Hütte verloren. Für die klare Silhouette liegt deshalb ausschließlich `captures/giebel02/f-0000720.png` in voller Auflösung zugrunde. Die lokale Datei `logs/giebel02.log` führt `CAMERA RECORD` und `CAMERA FOOT` für Tick 720 mit Zähler 668. Die Kontur in Stationstinte mit kupferner Kante ersetzt einen ersten dunklen Streifen am Himmel, der die Äste verschluckte. Die Typografie sitzt jetzt etwas tiefer, damit die Schlagzeile auch in einer quadratischen Vorschau vollständig bleibt. Es wurden weder weitere Bäume noch Lichter oder Gebäude ergänzt.

[quellen.py](quellen.py) gleicht die konkreten Aufnahmezeitpunkte gegen die lokalen Belege ab. Die Logdateien bleiben am Aufnahmeort. `quellen/quellen.json` enthält die Originalpfade, Prüfwerte und SHA-256. Nur die beiden genannten nativen Bilder fließen ein. Die 648 Pixel breiten Landschaftsproben dienten ausschließlich der Motivsuche.

## Dateien

Medienordner `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/07-shorts-cozy/cover/`. Der [Dateiindex](manifest.json) enthält relative Pfade, Maße, Bytezahlen, SHA-256 und Prüfwerte. Die Titelbilder sind RGB-PNGs mit 1080 × 1920 Pixeln.

| Variante in `intern/` | Wohnraumstudie | Winterhang |
| --- | --- | --- |
| Deutsch | `05-ofen-de.png` | `06-welt-de.png` |
| Englisch | `05-ofen-en.png` | `06-welt-en.png` |
| Deutsch ohne Marke | `05-ofen-de-ohne-marke.png` | `06-welt-de-ohne-marke.png` |
| Englisch ohne Marke | `05-ofen-en-ohne-marke.png` | `06-welt-en-ohne-marke.png` |
| Ohne Schrift und Verläufe | `05-ofen-clean.png` | `06-welt-clean.png` |

`master/` enthält `05-ofen` und `06-welt` jeweils als selbstständige SVG-Datei und OpenRaster-Datei mit acht Ebenen. Die ursprünglichen Aufnahmen und die Wortmarke liegen separat unter `quellen/`. Bei einem Sprachwechsel „Titel“ und „Kontur“ der gewünschten Sprache gemeinsam einblenden und das andere Paar ausblenden. Die Ebene „Arbeitstitel · Eisplanet“ lässt sich unabhängig entfernen. Für die textfreie Ansicht nur „Originalaufnahme“ sichtbar lassen. Die Sprachzeilen und ihre Kurven stehen in [layout.json](layout.json), der Buchstabensatz in [satz.py](satz.py) und die Licht- und Konturebenen in [gestaltung.py](gestaltung.py).

## Abnahme der Titelbilder

![Beide Motive unter einer simulierten Bedienmaske, mit Markierungen der Originalausschnitte sowie Vorschauen im Quadrat und im Raster.](beschnitt.jpg)

Alle zehn Fassungen bei 180 Pixeln Breite geprüft. Die erhobene Pfote und das Gesicht bleiben gut erkennbar. Bei 06 trennen sich die Dachkante und der Stamm auch in der Kleinansicht. Die zusätzlichen Proben in `sicher/` simulieren 1:1, 3:4, 4:5 und Bedienflächen. In 3:4, 4:5 und 9:16 bleiben beide Wortmarken sichtbar. Im mittigen Quadrat fällt die Marke von 06 vollständig oberhalb des Beschnitts weg. Die erste Textzeile bleibt erhalten. Bei 05 berührt der obere Quadratrand die Ohrspitze. Die großen Prüfbögen und die 360 und 180 Pixel breiten Einzelansichten liegen unter `sichtung/`.

Der Test kombiniert die E310-Reserve mit den Abständen aus [Metas Leitfaden für Story-Bilder](https://en-gb.facebook.com/business/ads-guide/update/image/instagram-story/outcome-leads/mobile-app?locale=en_GB), am 30.12.2026 abgerufen. Bei 14 Prozent Abstand oben, 35 Prozent unten und 6 Prozent seitlich bleiben nach der zusätzlichen Reserve x 96–900 und y 269–1248 für Titel und Kernmotiv. Die dunklen Randflächen im Prüfbogen sind lokale Simulationen. Es gab keinen Upload oder Test im Plattformkonto.

- Die mintfarben umrahmten Bereiche wurden in allen zehn Vollausgaben pixelgenau gegen die Quellen geprüft. Bei 05 sind das Ohren, Gesicht und Pfote. Bei 06 sind es Dach, Hüttenfront, Fenster und ein Streifen des Schattens.
- Die gespeicherten SVGs ergeben in deutscher Ansicht pixelgenau die exportierten PNGs. Über die zehn unabhängigen Rekonstruktionen der ORA-Stapel liegt die höchste mittlere absolute Abweichung je RGB-Kanal unter 0,195 von 255. Der größte lokale Rundungsunterschied beträgt drei Stufen.
- Der lokale Helligkeitskontrast der Schriftfüllung gegen ihre Kontur beträgt im Minimum 7,605 zu 1 bei 05 und 9,301 zu 1 bei 06. Gemessen wird die relative sRGB-Helligkeit an Buchstabenkernen mit Alpha ab 250 gegenüber der Konturebene unmittelbar unter der Füllung.

## Rechte und Neuaufbau

Projektaufnahmen und handgezeichnete Wortmarke aus E318. Fira Sans Bold von Mozilla Foundation und Telefónica S.A. aus dem Projektbestand, ursprünglich `bevy_feathers` 0.20.0. Originalschrift, SIL OFL 1.1 und Herkunft stehen unter `quellen/schrift/`. Die Titelbilder tragen keinen Ton. Keine Freigabe zur Veröffentlichung, Werbeschaltung oder Weitergabe an Dritte. Playtest-Feedback ausstehend.

Für die reine Integritätsprüfung reicht der erste Python-Aufruf. Zum Neuaufbau die weiteren Befehle in einer Arbeitskopie im Verzeichnis dieser Anleitung ausführen. [cover.py](cover.py) benötigt nur den mitgelieferten Quellordner. [pruefen.py](pruefen.py) aktualisiert die Ansichten und den Index. Der bearbeitbare Satz und die Skripte liegen auch unter `bearbeitung/`.

```powershell
$paket = 'F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/07-shorts-cozy/cover'
$ffmpeg = 'E:/Studio/tools/ffmpeg.exe'
python -B pruefen.py $paket --check
python -B cover.py $paket --ffmpeg $ffmpeg
python -B pruefen.py $paket --ffmpeg $ffmpeg
```

Der ursprüngliche Quellenimport verwendet `python -B quellen.py F:/Eisplanet-Marketing-20261230 $paket` und benötigt den lokalen Aufnahmebestand. Geprüft mit CPython 3.11.18, resvg-py 0.6.0, Pillow 13.0.0, NumPy 2.4.6, fontTools 4.69.1, uharfbuzz 0.57.0 und FFmpeg 9.0.2.
