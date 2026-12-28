# Werkzeugbilder des Waldplaneten

## Laufende 3D-Fassung

Die räumlichen Formen und der [Shader](paint.wesl) sind Eigenentwicklungen für Eisplanet. Es gelten die Nutzungsrechte des Projekts. [Atem und Feuerstein](../../src/forest_planet/tool_vfx/mist.rs), [Flammen](../../src/forest_planet/tool_vfx/flames.rs) und [Lava und Plasma](../../src/forest_planet/tool_vfx/molten.rs) erzeugen räumliche Querschnitte. Bei der Lava Gun transportieren die Vertexdaten mitfließende Oberflächenkoordinaten und die Glutstärke. Der Shader bildet daraus eine blickdichte Schmelze mit Kruste und hellen Adern und schreibt die Tiefe. Die übrigen Werkzeuge verwenden weiterhin sRGB-Farbwerte und gerades Alpha. Für diese berechnet der Shader die Helligkeit aus der Oberflächennormale und der Blickrichtung und mischt die Farben in linearem Licht mit vormultipliziertem Alpha. [Geometrie und Schmelzpartikel](../../src/forest_planet/tool_vfx/volume.rs) verwenden keine Bildkacheln. Der alte Atlas bleibt für die bestehende Paketliste und zur Reproduktion der älteren Belege erhalten.

## Archiv der früheren Zeichnungen

Die Grafiken entstanden für Eisplanet am 28.12.2026. Die drei Python-Quellen zeichnen jede Phase aus eigenen Kurven, Flächen und Farbschichten. Sie enthalten keine fremden Bildpixel. Die Zeilen laufen von oben nach unten, die Phasen von links nach rechts.

| Zeile ab 0 | Varianten in Spielreihenfolge | Quelle und Nutzung |
| --- | --- | --- |
| 0–3 | `atem`, `feuerstock`, `feuerzeug`, `sturmfeuerzeug` | [E260](../../tools/tool_vfx/e260.py), eigene Arbeit für Eisplanet, CC0-1.0 |
| 4–8 | `bunsenbrenner`, `unkrautbrenner`, `doppel_unkrautbrenner`, `flammenwerfer`, `grosser_flammenwerfer` | [E261](../../tools/tool_vfx/e261.py), eigene Arbeit für Eisplanet, Nutzungsrechte des Projekts |
| 9–13 | `lava_gun`, `lavawerfer`, `plasmapistole`, `plasmagewehr`, `plasmawerfer` | [E262](../../tools/tool_vfx/e262.py), eigene Arbeit für Eisplanet, CC0-1.0 |
| 14 | `lava_splash`, nur bei bestätigtem Kontakt | [E262](../../tools/tool_vfx/e262.py), CC0-1.0 |

Für das zusammengesetzte Bild und den eigenen [Shader](paint.wesl) gelten die Nutzungsrechte des Projekts. [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) gilt für die einzeln gekennzeichneten Quellen und die daraus erzeugten Einzelzeichnungen.

## Gestaltungsgrundlage

- [E177](../studio/e177/burner_reference.png) zeigt die Brennerreferenz, [E179](../studio/e179/README.md) das Kontaktlicht und die Funken. Der Atem braucht weiche, nicht additive Teilwolken. Eine Flamme zwischen Düse und Ziel braucht einen anderen Bildaufbau als ein aufrechter Funke.
- Bei den [E240-Originalen](../../art/claude-cozy/effekte/README.md) dienten Gasflamme, Mündung und Projektilkörper als Form- und Farbreferenz. Dampf und Schmelzspritzer nutzt die gemeinsame Kontaktdarstellung weiterhin direkt. Die neuen Bilder unterscheiden die Werkzeugstufen auch bei geringer Effektdichte.
- [E226-Werkzeuge](../models/e226/README.md), [Handschuhe und Visier](../models/player/README.md) und [E225-Ton](../audio/tools/CREDITS.md) bleiben eigenständige Originalressourcen. Der Atlas verändert sie nicht.

## Erzeugen und laden

Im Repository mit Python und Pillow 13.0.0 einschließlich WebP ausführen.

```powershell
python -B tools/tool_vfx/bake.py
```

Der [Generator](../../tools/tool_vfx/bake.py) liest die Reihenfolge aus dem lokalen Spielkatalog. Er prüft zwölf verschiedene Einzelbilder pro Zeile und erzeugt [frames.png](frames.png) sowie die [animierte Übersicht](../../docs/abnahme/tool_vfx/loops.webp).

Die PNG-Datei enthält sRGB-Farbwerte mit geradem Alpha. Jede 128 × 128 große Kachel speichert acht getrennt berechnete Stufen linksbündig untereinander, von 128 × 64 bis 1 × 1. Beim Verkleinern gewichtet der Generator die linearen Farbwerte mit Alpha. Die damalige Ladefunktion und der frühere Shader im Stand `70490929` interpolierten zwei Phasen derselben Zeile. Die 180 Ebenen einschließlich aller Mips belegten zusammen 7.864.560 Byte an Bilddaten.
