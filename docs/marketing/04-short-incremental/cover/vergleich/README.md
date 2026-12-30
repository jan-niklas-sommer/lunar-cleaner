# Ein Hauch. Dann Feuer. · A breath. Then fire.

**E313 · Zusätzliches Vergleichscover für die interne Sichtung, 30.12.2026. „Eisplanet“ ist Arbeitstitel.** Das ursprüngliche Pilzmotiv bleibt separat erhalten. Dieses Titelbild ist eine gekennzeichnete Gegenüberstellung zweier echter Durchläufe. Es gehört außerhalb der Galerie einzelner Spielaufnahmen.

![Links auf dem Schnee ein kleiner grüner Fleck nach dem ersten Atemzug. Rechts ist nach dem ersten Einsatz des Brenners eine deutlich größere grüne Fläche sichtbar. Darunter stehen die Feldzeichen der beiden Werkzeuge. Deutsche und englische Fassung sowie textfreier Vergleich.](kontakt.jpg)

## Was der Vergleich zeigt

Die Kamera folgt in beiden Durchläufen demselben Weg über den verschneiten Boden. Links bleibt nach der ersten Buchung für den Atem ein kleiner grüner Punkt. Rechts liegt nach der ersten Buchung des doppelten Unkrautbrenners eine breite grüne Fläche frei. Der Titel bezieht sich auf den Wechsel zum Brenner. Eine Flamme wurde im Schnee weder eingezeichnet noch hinzugeschnitten.

| Beleg | Linke Aufnahme | Rechte Aufnahme |
| --- | --- | --- |
| Original | `captures/spur0p/f-0000257.png` | `captures/spur6p/f-0000257.png` |
| Zustand beim Start | Neuer Spielstand | Fortsetzung aus `eisern14b` |
| Werkzeug | Atem | Doppelter Unkrautbrenner |
| Lokaler Nachweis | `logs/spur0p.log` | `logs/spur6p.log` |
| Erste Buchung dieses Durchlaufs | Frame 250, Buchung 1 | Frame 251, Buchung 5828 |
| Dafür protokollierte Fläche | 0,0099746234 m² | 0,2499997283 m² |
| Gewähltes Bild | Frame 257, Kameratakt 205 | Frame 257, Kameratakt 205 |
| Verschiebung in Pixeln | −303 horizontal, −536 vertikal | +129 horizontal, −536 vertikal |

Beide Bilder stammen aus demselben internen Aufnahmebuild `hofbau` mit der Bank `bots` auf `cb18269055c43aba87b0616dcf756e516700c02a`. Die Kamera läuft mit 30 Bildern pro Sekunde, Welt-Seed 42, Radius 2000 m und Lichtprofil `clear-ice-day`. Aufnahmebeginn, Sichtwinkel und Kamerafahrt stimmen überein. `rail.tsv` und `controls.tsv` sind zwischen den Aufnahmen bytegleich. Die Steuerdatei schaltet die Wärme bei Kameratakt 198 ein. Die erste Buchung erfolgt rechts einen Frame später als links. In beiden Durchläufen liegt beim gewählten Frame genau eine neue Buchung vor.

Die rechte Aufnahme setzt den erspielten Stand aus `eisern14b` fort. Die SHA-256 des übernommenen Spielstands stimmt mit dem dortigen Speicherpunkt überein. Das Kaufprotokoll in `logs/eisern14b.log` belegt bei Takt 322 den Erwerb des Werkzeugs der Stufe 6 für 225,00 aus der Teamkasse und bestätigt die Ausrüstung. Beide Durchläufe zeigen getrennte Fortschrittsstände. Zwischen den Aufnahmen liegt kein Sofortkauf. Die Einzelbuchungen erlauben keine allgemeine Aussage über die Leistung pro Sekunde. Deshalb enthält der Entwurf keine Multiplikatoren oder Preiszeilen.

## Gestaltung und mobile Prüfung

Beide Originaldateien bleiben in voller Größe erhalten. Die Ansicht zeigt zwei Ausschnitte mit je einem Quellpixel pro Ausgabepixel. Eine geschwungene Trennlinie markiert den Bildwechsel. Der Pfeil gehört zum Satz. Die beiden Feldzeichen sind eine eigene Legende außerhalb des Spielbilds. Das textfreie Motiv zeigt nur die beiden Ansichten, die Trennlinie und den redaktionellen Rahmen.

Die erste Sichtung umfasste auch eine längere Spur in Frame 288. Sie reichte tief in die untere Bedienfläche. Der Vergleich der beiden ersten Buchungen in Frame 257 bleibt auch bei verdecktem unteren Bildschirmrand vollständig. Die alternative Aufnahme `spur6sd` hat abweichende Steuereingaben. In der gewählten Einstellung liegt der Größeneindruck ausschließlich an den Aufnahmen.

![Proben mit verdeckten Randbereichen. Beide Titel und beide grünen Stellen bleiben in der freien Bildmitte. Die Zusatzzeichen am unteren Rand verschwinden hinter der simulierten Bedienfläche. Rechts stehen mittige Zuschnitte für Quadrat, 3:4 und 4:5.](beschnitt.jpg)

- Alle fünf PNGs bei 360 und 180 Pixeln Breite gesichtet. Beide grünen Stellen sind bei 180 Pixeln einzeln zu erkennen. Die obere und die untere Textzeile hatten im ersten englischen Entwurf drei Pixel Überschneidung. Nach der Korrektur ergeben sich am engsten Punkt zwölf Pixel Abstand, auf Deutsch 19 Pixel.
- Die E310-Sicherheitsreserve reicht von x 96 bis 900 und von y 269 bis 1248. Marke, Satz, Pfeil und die beiden Motivfelder liegen innerhalb dieser Grenzen. Die ergänzenden Feldzeichen unter den Bildern können in der simulierten Bedienfläche verdeckt sein. Der vollständige Vergleich steht oberhalb davon. Im mittigen Quadrat bleiben beide Zeilen und die Feldzeichen sichtbar. Die vorläufige Wortmarke fällt dort bewusst weg. Die Proben sind lokale Simulationen. Es gab keinen Test im Plattformkonto.
- Die beiden mintfarben markierten Motivfelder stimmen im RGB-Vergleich in allen fünf Fassungen pixelgenau mit den zugeordneten Originalausschnitten überein. Die zusätzliche Farbprüfung kontrolliert, ob die grünen Stellen vollständig in den markierten Feldern liegen. Sie misst keine Spielfläche.
- Die PNGs beider Kameras liegen bytegleich im SVG. Der sichtbare deutsche SVG-Master entspricht pixelgenau dem deutschen PNG. Die separat gerasterten Ebenen der OpenRaster-Datei ergeben beim erneuten Zusammensetzen weniger als 0,009 Stufen mittlere Abweichung pro RGB-Kanal und höchstens drei Stufen lokale Rundungsdifferenz. Der Mindestkontrast der Schriftkerne gegen die Kontur beträgt 8,297 zu 1. Gemessen wird die relative sRGB-Helligkeit an Buchstabenpixeln mit Alpha ab 250.

## Dateien

Medienordner `Eisplanet-Intern/04-short-incremental/cover/vergleich/`. Der [Dateiindex](manifest.json) enthält Maße, relative Pfade, Bytezahlen, SHA-256 und Prüfwerte. Die PNGs liegen als RGB mit 1080 × 1920 Pixeln vor.

| Sprache | Mit Arbeitstitel | Ohne Wortmarke |
| --- | --- | --- |
| Deutsch | `intern/02-spur-de.png` | `intern/02-spur-de-ohne-marke.png` |
| Englisch | `intern/02-spur-en.png` | `intern/02-spur-en-ohne-marke.png` |
| Ohne Schrift | entfällt | `intern/02-spur-clean.png` |

`master/02-spur.svg` und `master/02-spur.ora` enthalten jeweils 16 getrennte Ebenen. Für den Sprachwechsel „Kontur“ und „Titel“ des gewünschten Sprachpaars einblenden und das jeweils andere Paar ausblenden. Die Ebene mit dem Arbeitstitel ist unabhängig schaltbar. Für das textfreie Motiv beide Sprachpaare, die Wortmarke, den Pfeil und die beiden Feldzeichen ausblenden und „Linienanfang ohne Schrift“ einblenden. Die echte Bilderfolge ist unter `02-capture/raw/` separat archiviert. Unter `quellen/` stehen die beiden Originalbilder, die Kamera- und Steuerdateien, die Vektorzeichen, die Schrift und der Quellenbeleg.

[layout.json](layout.json) steuert beide Übersetzungen, Typografie, die Positionen und die Trennkurve. [satz.py](satz.py) setzt die Schrift als Vektorpfade. [gestaltung.py](gestaltung.py) enthält die editierbaren Rahmenformen. [cover.py](cover.py) erzeugt Master und Ansichten. [pruefen.py](pruefen.py) prüft den Ebenenstapel, die Kontraste, die Ansichten und den Index. [quellen.py](quellen.py) gleicht bei der Erstübernahme die Originale zusätzlich mit dem separat gepackten E311-Archiv ab. Private Logs bleiben lokal.

## Rechte und Neuaufbau

Die Aufnahmen und die Feldzeichen stammen aus dem Projekt. Die Originalvektoren `atem.svg` und `doppel_unkrautbrenner.svg` liegen in `assets/studio/cozy/icons/equipment/` des Quellstands `546b4eb0`. Die zugehörigen 48er-Rasterbilder stimmen mit jenen der Aufnahmebank `bots` überein. Projektnachweise stehen unter `docs/studio/cozy/icons/README.md` und in E311 unter `02-capture/herkunft/`. Die austauschbare Wortmarke stammt aus E318. Fira Sans Bold von Mozilla Foundation und Telefónica S.A. kommt aus dem Projektbestand, ursprünglich `bevy_feathers` 0.20.0. Originalschrift, SIL OFL 1.1 und Herkunft stehen unter `quellen/schrift/`. Keine Tonspur. Ausschließlich interne Prüfung. Keine Freigabe zur Veröffentlichung, Werbeschaltung oder Weitergabe an Dritte. Playtest-Feedback ausstehend.

Für die reine Integritätsprüfung reicht der erste Python-Aufruf. Die weiteren Befehle in einer Arbeitskopie im Verzeichnis dieser Anleitung ausführen. Die bearbeitbaren Quellen sind auch im Medienordner unter `bearbeitung/` enthalten.

```powershell
$paket = 'F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/04-short-incremental/cover/vergleich'
$ffmpeg = 'E:/Studio/tools/ffmpeg.exe'
python -B pruefen.py $paket --check
python -B cover.py $paket --ffmpeg $ffmpeg
python -B pruefen.py $paket --ffmpeg $ffmpeg
```

Der ursprüngliche Quellenimport verwendet `python -B quellen.py F:/Eisplanet-Marketing-20261230 $paket`. Er benötigt die lokalen Aufnahmen, die ursprünglichen Belege und das interne E311-Archiv. Geprüft mit CPython 3.11.18, resvg-py 0.6.0, Pillow 13.0.0, NumPy 2.4.6, fontTools 4.69.1, uharfbuzz 0.57.0 und FFmpeg 9.0.2.
