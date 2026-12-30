# Es fängt klein an. · Start small.

**E313 · Internes Titelbild im Hochformat, 30.12.2026. „Eisplanet“ ist ausschließlich Arbeitstitel.** Es gibt fünf Fassungen mit identischem Bildausschnitt. Die textfreie Datei ist bytegenau das Original.

![Der schneebedeckte Pilz im Wald, dazu der deutsche und der englische Titel und das unveränderte Kamerabild.](kontakt.jpg)

## Motiv und Herkunft

Ein Pilz ragt aus dem Schnee. Seine helle Kappe steht vor dem langen Schatten des Waldrands. Die zweite Zeile nimmt den Bogen der Kappe auf. Im Vergleich dazu wäre die deutsche Werkbank bei 180 Pixeln kaum lesbar gewesen. Eine Schrift über ihrem Bedienfeld hätte Preise und Ausrüstung verdeckt. Das gewählte Bild kommt ohne eingeblendete Bedienoberfläche aus.

Die einzige Quelle ist `captures/fund02/f-0000454.png`. Der Kamerasatz 454 mit Zähler 402 in `logs/fund02.log` weist das Werkzeug `atem` aus. Die Aufnahmen der Ausrüstungsseiten aus `atem01` und `eisern08` wurden ausschließlich bei der Auswahl gesichtet. Es werden weder verschiedene Spielstände zusammengefügt noch Geldstände übertragen.

Die Größenwirkung gehört zur Bildidee. Sie enthält kein Versprechen, den Pilz sammeln, auftauen oder kaufen zu können. Dieses Standbild belegt den Ort und die frühe Ausrüstung im Kameraprotokoll. Die tatsächliche Entwicklung von Belohnung, Kauf und Werkzeugleistung muss der Film mit eigenen Buchungen zeigen.

[quellen.py](quellen.py) gleicht das native Bild mit den Aufnahmebelegen ab. Die Rohlogs verbleiben lokal. Im Paket stehen die Quelle und der Dateihash unter `quellen/quellen.json`. Für die Gestaltung wurden ausschließlich die separate Wortmarke, Schrift, Konturen und Randverläufe ergänzt. Der Bildausschnitt bleibt vollständig.

## Ausgaben und Bearbeitung

Medienordner `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/04-short-incremental/cover/`. Der [Dateiindex](manifest.json) enthält Maße, relative Pfade, Bytezahlen, SHA-256 und Prüfwerte. Die PNGs sind RGB-Bilder mit 1080 × 1920 Pixeln.

| Fassung in `intern/` | Mit Arbeitstitel | Ohne Wortmarke |
| --- | --- | --- |
| Deutsch | `02-klein-de.png` | `02-klein-de-ohne-marke.png` |
| Englisch | `02-klein-en.png` | `02-klein-en-ohne-marke.png` |
| Textfrei | entfällt | `02-klein-clean.png` |

`master/02-klein.svg` enthält die Originalaufnahme und eingebettete Vektorpfade. `master/02-klein.ora` bietet dieselben acht Ebenen als OpenRaster-Datei. Beim Sprachwechsel „Titel“ und „Kontur“ der gewünschten Sprache gemeinsam einblenden und das andere Paar ausblenden. Die Ebene „Arbeitstitel · Eisplanet“ lässt sich unabhängig entfernen. Für die textfreie Ansicht nur „Originalaufnahme“ sichtbar lassen. Der Text und die Zeilenkurven stehen in [layout.json](layout.json), der Buchstabensatz in [satz.py](satz.py) und die Licht- und Konturebenen in [gestaltung.py](gestaltung.py).

## Abnahme des Titelbilds

![Beide Sprachfassungen mit markierter Satzreserve, simulierter Bedienfläche und mittigen Rasterbeschnitten.](beschnitt.jpg)

Im englischen Erstentwurf berührte das „t“ in „Start“ den oberen Rand des „l“. Der größere Durchschuss trennt die Konturen. In der deutschen Fassung hat der Punkt des „i“ Platz unter der ersten Zeile. Bei 180 Pixeln bleibt der Pilz zwischen der Aufschrift und dem unteren Bedienbereich vollständig erkennbar.

Alle fünf Varianten bei 180 Pixeln Breite gesichtet. Die zusätzlichen Proben in `sicher/` simulieren 1:1, 3:4, 4:5 und Bedienflächen. In 3:4, 4:5 und 9:16 bleibt die Marke vollständig sichtbar. Im mittigen Quadrat fällt sie bewusst oberhalb des Beschnitts weg. Die Schlagzeile bleibt vollständig. Es gab keinen Upload oder Test im Plattformkonto. Unter `sichtung/` liegen die großen Prüfbögen und die Einzelansichten in 360 und 180 Pixeln Breite.

Die Simulation kombiniert die E310-Reserve mit den Abständen aus [Metas Leitfaden für Story-Bilder](https://en-gb.facebook.com/business/ads-guide/update/image/instagram-story/outcome-leads/mobile-app?locale=en_GB), am 30.12.2026 abgerufen. Bei 14 Prozent Abstand oben, 35 Prozent unten, 6 Prozent seitlich und der zusätzlichen Reserve bleiben x 96–900 und y 269–1248 für Titel und Kernmotiv.

- Das mintfarben gerahmte Feld mit dem Pilz ist in allen fünf Fassungen pixelidentisch mit dem Kamerabild. Der deutsche SVG-Master rendert pixelgenau wie die exportierte PNG-Datei.
- Die unabhängige Rekonstruktion aus dem ORA-Stapel weicht im Mittel pro RGB-Kanal um weniger als 0,116 von 255 ab. Der größte lokale Rundungsunterschied beträgt drei Stufen.
- Der lokale Helligkeitskontrast der Schriftfüllung gegen ihre Kontur beträgt im Minimum 7,939 zu 1. Gemessen wird die relative sRGB-Helligkeit an Buchstabenkernen mit Alpha ab 250 gegenüber der Konturebene unmittelbar unter der Füllung.

## Rechte und Neuaufbau

Projektaufnahme und handgezeichnete Wortmarke aus E318. Fira Sans Bold von Mozilla Foundation und Telefónica S.A. aus dem Projektbestand, ursprünglich `bevy_feathers` 0.20.0. Originalschrift, SIL OFL 1.1 und Herkunft stehen unter `quellen/schrift/`. Keine Tonspur. Keine Freigabe zur Veröffentlichung, Werbeschaltung oder Weitergabe an Dritte. Playtest-Feedback ausstehend.

Für die reine Integritätsprüfung reicht der erste Python-Aufruf. Zum Neuaufbau die weiteren Befehle in einer Arbeitskopie im Verzeichnis dieser Anleitung ausführen. [cover.py](cover.py) benötigt nur den mitgelieferten Quellordner. [pruefen.py](pruefen.py) aktualisiert die Ansichten und den Index. Der bearbeitbare Satz und die Skripte liegen auch unter `bearbeitung/`.

```powershell
$paket = 'F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/04-short-incremental/cover'
$ffmpeg = 'E:/Studio/tools/ffmpeg.exe'
python -B pruefen.py $paket --check
python -B cover.py $paket --ffmpeg $ffmpeg
python -B pruefen.py $paket --ffmpeg $ffmpeg
```

Der ursprüngliche Quellenimport verwendet `python -B quellen.py F:/Eisplanet-Marketing-20261230 $paket` und benötigt den lokalen Aufnahmebestand. Geprüft mit CPython 3.11.18, resvg-py 0.6.0, Pillow 13.0.0, NumPy 2.4.6, fontTools 4.69.1, uharfbuzz 0.57.0 und FFmpeg 9.0.2.
