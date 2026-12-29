# Waldmuseum – Werkstatt

Die Zeichnungen in diesem Ordner wurden für diesen Branch als editierbare Vektorgrafiken gezeichnet. Es sind keine externen Bilder, eingebetteten Schriftdateien oder fremden Iconsets enthalten. Die Motive beziehen sich auf die [vorhandenen Fundmodelle des Projekts](../claude-cozy/discoveries/README.md). Die Modelle, ihr Untergrund und die für Spielzustände maßgeblichen Masken bleiben bei ihren bisherigen Quellen.

## Fundtafeln

Der [Motivkatalog](illustrations/README.md) stellt die sieben Arten, ihre Umrisse und neun Erzählvarianten gegenüber. Die Schatten im Buch sind grafische Ausschnitte dieser Zeichnungen. Für das tatsächliche Eis zählen allein die vom jeweiligen 3D-Modell abgeleiteten Cozy-Masken.

## Papier und Einband

| Quelle | Verwendung |
| --- | --- |
| [book.svg](paper/book.svg) | Leineneinband, Leseband, Faden, Doppelseite mit Papierkorn, Klammern und Randzeichnungen |
| [slot.svg](paper/slot.svg) | Eingeklebte Karte im Register |
| [selection.svg](paper/selection.svg) | Rahmen und Lesezeichen der geöffneten Tafel |
| [seal.svg](paper/seal.svg) | Prägestempel des Hauses |
| [label.svg](paper/label.svg) | Dunkles Feldschild mit kupferfarbener Ecke |
| [lens.svg](paper/lens.svg) und [pen.svg](paper/pen.svg) | Wechsel zwischen Zeichnung und Original |
| [stand.svg](paper/stand.svg) | Türkise Schaufläche mit Drehrichtung für die Vitrine |

Papier und Schrift sind getrennt. Das Buch verwendet die vorhandenen Fira-Sans-Schnitte über [die zuständige Ansicht](../../src/forest_planet/museum/book.rs). Die [Bevypunk-Referenz](https://github.com/IDEDARY/Bevypunk) diente der Orientierung für die Gliederung und die Reaktion beim Überfahren einer Karte. Alle SVG-Pfade, der Buchaufbau und die Exponatzeichnungen liegen hier im Branch.

Die Papiergrafiken werden mit Node.js und `sharp` in doppelter Auflösung ausgegeben. Von der Projektwurzel aus neu zeichnen oder mit `--check` die eingecheckten Dateien ohne Schreibzugriff prüfen.

```powershell
node art/waldmuseum/paper/export.cjs --check
node art/waldmuseum/illustrations/export.cjs --check
```

Die Dateien in [assets/museum/caps](../../assets/museum/caps/) beschreiben ausschließlich die sichtbare Oberfläche der Schneewehe. Bei einer Änderung eines Originalmodells die dazugehörige Silhouette vom Modellverantwortlichen übernehmen und den [Geometrieprüfer](../../tools/waldmuseum/caps.py) mit Python und Pillow ausführen. `--check` vergleicht Quellmanifest und die sieben Hüllen, ohne etwas zu schreiben.

```powershell
python -B tools/waldmuseum/caps.py --check
```
