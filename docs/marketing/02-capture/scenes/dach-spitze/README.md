# Vergleich der Dachkanten

Die [Giebelprobe](controls.tsv) und die [seitliche Kamerafahrt](rail.tsv) beginnen am äußeren Ende der Schuppentraufe. Die Blickrichtung folgt der Kante. Das Tageslicht zeigt die Materialgrenze deutlicher als die Abendaufnahme. Der [Vermesser](../../director/traufe.rs) hat die Spielkontakte, deren Ergebnis und die anschließend veränderten Eckpunkte unabhängig voneinander aufgezeichnet.

## Sichtprüfung

| Probe | Sichtbares Ergebnis | Verwendung |
| --- | --- | --- |
| [dach01](../dach-schuppen/) | Der Strich beginnt zu tief und trifft die Wand hinter dem Zapfen. | Verworfen |
| [dach02 und dach03](../dach-licht/) | Zwei Zapfen schmelzen nacheinander vor dem leuchtenden Fenster. Im oberen Dachbereich entsteht später eine gezackte Kante. | Zapfen vor dem Fenster |
| dach04 | Bei 225 öffnet sich die obere Traufe zuerst. 249 und 270 zeigen einen schmalen Holzsteg vor den unterschiedlich hohen Schneeabschnitten. | Verworfen |
| [dach05](../dach-vordach/) | Die beiden Zapfen an der flacheren Dachseite sind sichtbar. Am Ende des Schwenks bleibt mittig ein hoher Schneerest. | Keine Schlussansicht |

## Aufnahme und Messung

Für die beiden Tageslichtproben gelten `--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean --mood clear-ice-day --resolution 540 960` mit einem eigenen Namen pro Aufnahme. Der [Starter](../../launch.py) protokolliert Assetmanifest und Regie in der externen Ablage.

| Aufnahme | Zusätzliche Einstellungen |
| --- | --- |
| dach04 | `--setting TRAUFE 6 --recipe <Szenenordner>/dach-spitze --frames 188 309 3 --max 320` |
| dach05 | `--setting TRAUFE 155 --recipe <Szenenordner>/dach-vordach --frames 195 405 6 --max 411` |

Bei dach04 ergeben sich 19 wirksame Impulse am Originaldach. Von den 749 Eckpunkten der verfeinerten Geometrie verschieben sich 183. Die zweite beschichtete Oberfläche reagiert auf fünf Impulse. Der Blick bei dach05 trifft zuerst die Zapfen 008 und 009. Sie verschwinden vollständig nach ihrem Rückzug in der eigenen Achse. Danach verändern sich 431 von 1.120 Dacheckpunkten. Das Sturmfeuerzeug bleibt auf 1,20 m Objektweite begrenzt. Die bezahlte Bodenfläche ist in beiden Aufnahmen konstant.

| Externer Beleg | SHA-256 |
| --- | --- |
| `logs/dach04.log` | `c3ca5cf2b5a807392d40e165f828def2171254af32e6cd6cc2e138a89601b3e8` |
| `logs/dach05.log` | `622609d67cd2f1421443183dc3c9a1d48a84337d60be85c3d4a0cd6c06b9e9b1` |
