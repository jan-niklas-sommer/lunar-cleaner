# Cozy-Texturen für Gebäude und Bäume

![Homebase](review/base_homebase.jpg)

23 eigene PBR-Texturen auf 90 GLBs: 45 Gebäude- und Versorgungsdateien in `../infrastructure/`, 45 Baum- und Totholzdateien in `../vegetation/`. Dazu 21 [Effektatlanten](../effekte/README.md). Noch **nicht** im Spiel registriert.

- [Manifest](manifest.json): Texturpfade, Farbräume, SHA-256, Dreiecke, Vorlagen
- [Prüfbericht](pruefung.json) und [Bilder](review/) je Modell aus vier Blickwinkeln, dazu LOD-Reihen
- [Kollision und Türen](../infrastructure/KOLLISION.md)

## Was sich geändert hat

Neu sind nur UV0, Tangenten, Texturen und Materialwerte. Dreiecke, Normalen, Knoten, Anker, Clips, Skins und `COL_*` sind je Datei identisch zum Stand `1c5d6d6f` (Gebäude) beziehungsweise zu `art/vegetation/` (Bäume). An UV-Nähten sind Eckpunkte verdoppelt.

Die freigegebenen Originale in `art/vegetation/` bleiben unberührt. Die texturierten Fassungen haben dieselben Dateinamen.

Nicht texturiert: Anzeigen, Leuchten, Gummi, Glas und die byteweise übernommenen Vertragsnetze. Nicht bearbeitet: Sträucher, Bodendecker, Pilze, Felsen, Roboter, Spieler, Ausrüstung.

Bei den Bäumen sind grobe Farbfelder der Rinde (`*_mark`, `*_shade`, `*_tip` …) an die Grundrinde angeglichen, weil die Zeichnung jetzt aus der Textur kommt. Blätter und Nadeln sind deckend auf die vorhandenen Körper gemalt, ohne Alpha.

## Einbau in Bevy

- **Pfade:** relative URIs, bei Gebäuden zum Beispiel `../../../texturen/holz_basecolor.png`. Für eine andere Ordnerstruktur `python -B umpfaden.py ZIEL [--praefix ../texturen]` verwenden. Das kopiert Modelle und Texturen und setzt die Pfade neu.
- **Farbräume:** BaseColor und Emissive sRGB, Normal und ORM linear. ORM: R Okklusion, G Rauheit, B Metall. Normalen nach glTF (Grün oben), Tangenten sind enthalten.
- **Farbe:** Die Texturen sind helle Tönungen. Die Palettenfarbe steckt im `baseColorFactor`, geteilt durch den Texturmittelwert. Die Zielfarbe steht linear in `material.extras.farbe_linear`. Wer Texturen abschaltet, muss diesen Wert einsetzen.
- **Mipmaps:** Die PNGs enthalten keine. Ohne Mipmaps flimmern Holz, Nadeln und Schindeln in der Ferne. Vorhandenen Weg aus `src/models/early/trim_mips.rs` oder KTX2 nutzen, Normalen und ORM dabei linear mitteln, anisotrope Filterung einschalten.
- **Sampler:** Wiederholen, nur `fenster` und `hirnholz` am Rand begrenzt. Bildhandles über Modelle hinweg teilen, alle GLBs nutzen dieselben 70 Dateien.
- **LOD:** Alle Stufen nutzen dieselben Texturen und Kachelmaße. Dächer wechseln von einzelnen Schindeln (LOD0) auf `schindelfeld` (LOD1/2).

## Neu erzeugen

```
python -B malen.py [name ...]      # Texturen
python -B anwenden.py [filter ...] # auf Modelle legen, wiederholbar bytegleich
python -B pruefen.py               # Form, UV, Tangenten, Pfade, Kachelnähte
python -B vorschau.py [filter ...] # Bilder
python -B manifest.py
```

`../infrastructure/alles.py` ruft `anwenden.py` für Gebäude selbst auf. Nach geänderter Materialzuordnung Gebäude neu bauen. Benötigt numpy und Pillow, für Bilder Chrome oder Edge und Netz.

## Eigentum

Eigene prozedurale Malerei, keine Fremdtexturen.
